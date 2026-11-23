use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
    vec::Vec,
};
use core::cell::{Cell, RefCell};

use crate::{
    error::Errno,
    header::{sys_select, sys_socket},
    out::Out,
    platform::{Pal, PalSocket, Sys},
};

use crate::header::{
    bits_arpainet::htons,
    errno::EINVAL,
    netinet_in::{IPPROTO_UDP, in_addr, sockaddr_in},
    sys_socket::constants::{AF_INET, SOCK_DGRAM},
    time::{self, timespec},
};

use super::{
    dns::{Dns, DnsQuery},
    sys::get_dns_server,
};

pub type LookupHost = Vec<in_addr>;

const MAX_CACHE_ENTRIES: usize = 128;

#[thread_local]
static CACHED_DNS_IP: Cell<u32> = Cell::new(0);
#[thread_local]
static HOST_CACHE: RefCell<BTreeMap<String, (LookupHost, i64)>> = RefCell::new(BTreeMap::new());
#[thread_local]
#[expect(clippy::type_complexity)]
static ADDR_CACHE: RefCell<BTreeMap<u32, (Vec<Vec<u8>>, i64)>> = RefCell::new(BTreeMap::new());

fn time_monotonic() -> timespec {
    let mut ts = timespec::default();
    let _ = Sys::clock_gettime(time::constants::CLOCK_MONOTONIC, Out::from_mut(&mut ts));
    ts
}

fn get_cached_dns_server() -> Result<u32, Errno> {
    let cached = CACHED_DNS_IP.get();
    if cached != 0 {
        return Ok(cached);
    }

    let dns_string = get_dns_server()?;
    let dns_addr = parse_ipv4_string(&dns_string).ok_or(Errno(EINVAL))?;
    CACHED_DNS_IP.set(dns_addr);
    Ok(dns_addr)
}

fn cache_insert<K: Ord, V>(map: &mut BTreeMap<K, (V, i64)>, key: K, val: V, ttl: u32, now: i64) {
    if ttl == 0 || ttl == u32::MAX {
        return;
    }
    if map.len() >= MAX_CACHE_ENTRIES {
        map.retain(|_, (_, exp)| *exp > now);
        if map.len() >= MAX_CACHE_ENTRIES {
            map.pop_first();
        }
    }
    map.insert(key, (val, now.saturating_add(i64::from(ttl))));
}

pub fn lookup_host(host: &str) -> Result<LookupHost, Errno> {
    let now = time_monotonic();
    {
        let mut cache = HOST_CACHE.borrow_mut();
        if let Some((addrs, expires_at)) = cache.get(host) {
            if now.tv_sec < *expires_at {
                return Ok(addrs.clone());
            }
            cache.remove(host);
        }
    }

    let dns_addr = get_cached_dns_server()?;
    match lookup_host_uncached(host, dns_addr) {
        Ok((addrs, min_ttl)) => {
            if !addrs.is_empty() {
                cache_insert(
                    &mut HOST_CACHE.borrow_mut(),
                    host.to_string(),
                    addrs.clone(),
                    min_ttl,
                    now.tv_sec,
                );
            }
            Ok(addrs)
        }
        Err(err) => {
            CACHED_DNS_IP.set(0);
            Err(err)
        }
    }
}

fn lookup_host_uncached(host: &str, dns_addr: u32) -> Result<(LookupHost, u32), Errno> {
    if let Some(host_direct_addr) = parse_ipv4_string(host) {
        // already an ip address
        return Ok((
            vec![in_addr {
                s_addr: host_direct_addr,
            }],
            0,
        ));
    }
    if host.is_empty() {
        return Ok((vec![], 0));
    }
    let tid = (time_monotonic().tv_nsec >> 16) as u16;

    let packet = Dns {
        transaction_id: tid,
        flags: 0x0100,
        queries: vec![DnsQuery {
            name: host.to_string(),
            q_type: 0x0001,
            q_class: 0x0001,
        }],
        answers: vec![],
    };

    let packet_data = packet.compile();

    let mut dest = [0_u8; size_of::<sockaddr_in>()];
    *plain::from_mut_bytes(&mut dest).unwrap() = sockaddr_in {
        sin_family: u16::try_from(AF_INET).expect("AF_INET is positive and below u16::MAX"),
        sin_port: htons(53),
        sin_addr: in_addr { s_addr: dns_addr },
        ..Default::default()
    };

    let sock = Sys::socket(AF_INET, SOCK_DGRAM, i32::from(IPPROTO_UDP))?;

    let timeout = sys_select::timeval {
        tv_sec: 7, // TODO: hardcoded, make it configurable?
        tv_usec: 0,
    };

    let _ = Sys::connect(sock, &dest)?;
    let _ = Sys::setsockopt(
        sock,
        sys_socket::constants::SOL_SOCKET,
        sys_socket::constants::SO_RCVTIMEO,
        unsafe {
            core::slice::from_raw_parts(
                (&raw const timeout).cast::<u8>(),
                core::mem::size_of::<sys_select::timeval>(),
            )
        },
    );

    Sys::sendto(sock, &packet_data, 0, None)?;

    let mut buf = vec![0u8; 65536];

    let (count, _srcaddr_len) = Sys::recvfrom(sock, Out::from_mut(&mut buf), 0, None)?;

    let response = Dns::parse(&buf[..count]).map_err(|_| Errno(EINVAL))?;
    let mut min_ttl = u32::MAX;
    let addrs: Vec<_> = response
        .answers
        .into_iter()
        .filter_map(|answer| {
            if answer.a_type == 0x0001 && answer.a_class == 0x0001 && answer.data.len() == 4 {
                min_ttl = min_ttl.min(answer.ttl());
                let addr = in_addr {
                    s_addr: u32::from_ne_bytes([
                        answer.data[0],
                        answer.data[1],
                        answer.data[2],
                        answer.data[3],
                    ]),
                };
                Some(addr)
            } else {
                None
            }
        })
        .collect();

    Ok((addrs, min_ttl))
}

pub fn lookup_addr(addr: &in_addr) -> Result<Vec<Vec<u8>>, Errno> {
    let now = time_monotonic();
    {
        let mut cache = ADDR_CACHE.borrow_mut();
        if let Some((names, expires_at)) = cache.get(&addr.s_addr) {
            if now.tv_sec < *expires_at {
                return Ok(names.clone());
            }
            cache.remove(&addr.s_addr);
        }
    }

    let dns_addr = get_cached_dns_server()?;
    match lookup_addr_uncached(addr, dns_addr) {
        Ok((names, min_ttl)) => {
            if !names.is_empty() {
                cache_insert(
                    &mut ADDR_CACHE.borrow_mut(),
                    addr.s_addr,
                    names.clone(),
                    min_ttl,
                    now.tv_sec,
                );
            }
            Ok(names)
        }
        Err(err) => {
            CACHED_DNS_IP.set(0);
            Err(err)
        }
    }
}

fn lookup_addr_uncached(addr: &in_addr, dns_addr: u32) -> Result<(Vec<Vec<u8>>, u32), Errno> {
    if addr.s_addr == 0 {
        return Ok((vec![], 0));
    }
    // TODO: unindent
    {
        let addr: [u8; 4] = addr.s_addr.to_ne_bytes();
        // Address intentionally backwards for reverse lookup
        let name = format!(
            "{}.{}.{}.{}.in-addr.arpa",
            addr[3], addr[2], addr[1], addr[0]
        );

        let mut timespec = timespec::default();
        if let Ok(()) = Sys::clock_gettime(
            time::constants::CLOCK_REALTIME,
            Out::from_mut(&mut timespec),
        ) {}; // TODO handle error
        let tid = (timespec.tv_nsec >> 16) as u16;

        let packet = Dns {
            transaction_id: tid,
            flags: 0x0100,
            queries: vec![DnsQuery {
                name,
                q_type: 0x000C,
                q_class: 0x0001,
            }],
            answers: vec![],
        };

        let packet_data = packet.compile();

        let mut dest_addr = [0_u8; size_of::<sockaddr_in>()];
        *plain::from_mut_bytes(&mut dest_addr).unwrap() = sockaddr_in {
            sin_family: u16::try_from(AF_INET).expect("AF_INET is positive and below u16::MAX"),
            sin_port: htons(53),
            sin_addr: in_addr { s_addr: dns_addr },
            ..Default::default()
        };

        let sock = Sys::socket(AF_INET, SOCK_DGRAM, i32::from(IPPROTO_UDP))?;

        let timeout = sys_select::timeval {
            tv_sec: 7, // TODO: hardcoded, make it configurable?
            tv_usec: 0,
        };

        let _ = Sys::connect(sock, &dest_addr)?;
        let _ = Sys::setsockopt(
            sock,
            sys_socket::constants::SOL_SOCKET,
            sys_socket::constants::SO_RCVTIMEO,
            unsafe {
                core::slice::from_raw_parts(
                    (&raw const timeout).cast::<u8>(),
                    core::mem::size_of::<sys_select::timeval>(),
                )
            },
        );

        let _bytes_sent = Sys::sendto(sock, &packet_data, 0, None)?;

        let mut buf = [0u8; 65536];

        let (count, _dstaddr_len) = Sys::recvfrom(sock, Out::from_mut(&mut buf), 0, None)?;

        match Dns::parse(&buf[..count]) {
            Ok(response) => {
                let mut min_ttl = u32::MAX;
                let names: Vec<_> = response
                    .answers
                    .into_iter()
                    .filter_map(|answer| {
                        if answer.a_type == 0x000C && answer.a_class == 0x0001 {
                            min_ttl = min_ttl.min(answer.ttl());
                            // answer.data is encoded kinda weird.
                            // Basically length-prefixed strings for each
                            // subsection of the domain.
                            // We need to parse this to insert periods where
                            // they belong (ie at the end of each string)
                            Some(parse_revdns_answer(&answer.data))
                        } else {
                            None
                        }
                    })
                    .collect();
                Ok((names, min_ttl))
            }
            Err(_err) => Err(Errno(EINVAL)),
        }
    }
}

fn parse_revdns_answer(data: &[u8]) -> Vec<u8> {
    if data.is_empty() || data[0] == 0 {
        return vec![0];
    }

    let mut cursor = 0;
    let mut index = 0;
    // First byte is a length; discard
    let mut output = data[1..].to_vec();
    let length = data.len() - 1;
    while index < length {
        let offset = data[index] as usize;
        // CVE-2024-21342
        if offset > length {
            return vec![0];
        }
        index = cursor + offset + 1;
        // First byte was skipped so index is one less
        output[index - 1] = b'.';
        cursor = index;
    }
    // Response is NUL terminated so we must preserve that for C
    match output.last_mut() {
        Some(nul) => *nul = b'\0',
        // XXX: Likely unreachable
        None => {
            debug_assert!(output.is_empty());
            output = vec![0];
        }
    }
    output
}

pub fn parse_ipv4_string(ip_string: &str) -> Option<u32> {
    let addr: core::net::Ipv4Addr = ip_string.trim().parse().ok()?;
    Some(u32::from_ne_bytes(addr.octets()))
}

#[cfg(test)]
mod tests {
    use alloc::str;
    use core::ffi::CStr;

    use super::parse_revdns_answer;

    // Actual response from a query
    const DNS_GOOGLE: &[u8] = &[3, 100, 110, 115, 6, 103, 111, 111, 103, 108, 101, 0];
    const EXPECTED_DNS_GOOGLE: &str = "dns.google\0";
    const EXPECTED_DNS_GOOGLE_RT: &str = "dns.google";

    // Fake response that has numbers within the name (e.g. like CDNs)
    const FAKE_WITH_NUMS: &[u8] = &[
        14, 102, 97, 107, 101, 45, 49, 48, 48, 45, 50, 45, 51, 45, 52, 8, 102, 111, 111, 98, 97,
        114, 50, 52, 4, 102, 97, 107, 101, 0,
    ];
    const EXPECTED_FAKE_RESPONSE: &str = "fake-100-2-3-4.foobar24.fake\0";
    const EXPECTED_FAKE_RESPONSE_RT: &str = "fake-100-2-3-4.foobar24.fake";

    const EMPTY_RESPONSE: &[u8] = &[0];
    const EXPECTED_EMPTY_RESPONSE: &str = "\0";
    const EXPECTED_EMPTY_RESPONSE_RT: &str = "";

    #[test]
    fn dns_response_dns_google() {
        let response = parse_revdns_answer(DNS_GOOGLE);
        assert_eq!(
            0,
            *response.last().unwrap(),
            "Response should end with a NUL byte"
        );

        let response_str = str::from_utf8(&response)
            .expect("Response is valid UTF-8; parsing shouldn't change that");
        assert_eq!(EXPECTED_DNS_GOOGLE, response_str);

        let response_cstr = CStr::from_bytes_with_nul(&response)
            .expect("Parsed response should have only one NUL byte");
        let response_cstr_str = response_cstr
            .to_str()
            .expect("Valid UTF-8 bytes to CStr to Rust str should be valid");
        assert_eq!(EXPECTED_DNS_GOOGLE_RT, response_cstr_str);
    }

    #[test]
    fn dns_response_fake_with_nums() {
        let response = parse_revdns_answer(FAKE_WITH_NUMS);
        assert_eq!(
            0,
            *response.last().unwrap(),
            "Response should end with a NUL byte"
        );

        let response_str = str::from_utf8(&response)
            .expect("Response is valid UTF-8; parsing shouldn't change that");
        assert_eq!(EXPECTED_FAKE_RESPONSE, response_str);

        let response_cstr = CStr::from_bytes_with_nul(&response)
            .expect("Parsed response should have only one NUL byte");
        let response_cstr_str = response_cstr
            .to_str()
            .expect("Valid UTF-8 bytes to CStr to Rust str should be valid");
        assert_eq!(EXPECTED_FAKE_RESPONSE_RT, response_cstr_str);
    }

    #[test]
    fn dns_response_empty() {
        let response = parse_revdns_answer(EMPTY_RESPONSE);
        assert_eq!(
            0,
            *response.last().unwrap(),
            "Response should end with a NUL byte"
        );

        let response_str = str::from_utf8(&response)
            .expect("Response is valid UTF-8; parsing shouldn't change that");
        assert_eq!(EXPECTED_EMPTY_RESPONSE, response_str);

        let response_cstr = CStr::from_bytes_with_nul(&response)
            .expect("Parsed response should have only one NUL byte");
        let response_cstr_str = response_cstr
            .to_str()
            .expect("Valid UTF-8 bytes to CStr to Rust str should be valid");
        assert_eq!(EXPECTED_EMPTY_RESPONSE_RT, response_cstr_str);
    }
}
