// Start code adapted from https://gitlab.redox-os.org/redox-os/relibc/blob/master/src/start.rs

use core::slice;

use alloc::{
    borrow::{Cow, ToOwned},
    boxed::Box,
    collections::BTreeMap,
    string::String,
    vec::Vec,
};
use object::{
    NativeEndian, elf,
    read::elf::{Dyn as _, FileHeader as _, ProgramHeader as _},
};

use crate::{
    c_str::CStr,
    header::{
        elf::{AT_BASE, AT_ENTRY, AT_PHDR, AT_PHENT, AT_PHNUM},
        unistd,
    },
    ld_so::{
        dso::{
            DT_RELR, DT_RELRENT, DT_RELRSZ, Dyn, FileHeader, ProgramHeader, Rel, Rela, Relocation,
            RelocationKind, Relr, apply_relr,
        },
        linker::{DebugFlags, Me},
    },
    platform::{auxv_iter, get_auxvs, logger::RELIBC_LOG_ENV_VAR_STR, types::c_char},
    start::Stack,
    sync::mutex::Mutex,
};

use super::{
    PATH_SEP,
    access::accessible,
    debug::_r_debug,
    linker::{Config, Linker},
    tcb::Tcb,
};

unsafe fn get_argv(mut ptr: *const usize) -> (Vec<String>, *const usize) {
    //traverse the stack and collect argument vector
    let mut argv = Vec::new();
    while unsafe { *ptr != 0 } {
        let arg = unsafe { *ptr };
        match unsafe { CStr::from_ptr(arg as *const c_char).to_str() } {
            Ok(arg_str) => argv.push(arg_str.to_owned()),
            _ => {
                eprintln!("ld.so: failed to parse argv[{}]", argv.len());
                unistd::_exit(1);
            }
        }
        ptr = unsafe { ptr.add(1) };
    }

    (argv, ptr)
}

unsafe fn get_env(mut ptr: *const usize) -> (BTreeMap<String, String>, *const usize) {
    //traverse the stack and collect argument environment variables
    let mut envs = BTreeMap::new();
    while unsafe { *ptr != 0 } {
        let env = unsafe { *ptr };
        if let Ok(arg_str) = unsafe { CStr::from_ptr(env as *const c_char).to_str() } {
            let mut parts = arg_str.splitn(2, '=');
            if let Some(key) = parts.next()
                && let Some(value) = parts.next()
            {
                envs.insert(key.to_owned(), value.to_owned());
            }
        }
        ptr = unsafe { ptr.add(1) };
    }

    (envs, ptr)
}

#[expect(unsafe_op_in_unsafe_fn)]
unsafe fn adjust_stack(sp: &mut Stack) {
    let mut argv = sp.argv_raw() as *mut usize;

    // Move arguments
    loop {
        let next_argv = argv.add(1);
        let arg = *next_argv;
        *argv = arg;
        argv = next_argv;
        if arg == 0 {
            break;
        }
    }

    // Move environment
    loop {
        let next_argv = argv.add(1);
        let arg = *next_argv;
        *argv = arg;
        argv = next_argv;
        if arg == 0 {
            break;
        }
    }

    // Move auxiliary vectors
    loop {
        let next_argv = argv.add(1);
        let kind = *next_argv;
        *argv = kind;
        argv = next_argv;
        let next_argv = argv.add(1);
        let value = *next_argv;
        *argv = value;
        argv = next_argv;
        if kind == 0 {
            break;
        }
    }
    sp.set_argc(sp.argc() - 1);
}

fn resolve_path_name<'a>(
    name_or_path: &'a str,
    envs: &BTreeMap<String, String>,
) -> Option<(Cow<'a, str>, &'a str)> {
    match name_or_path.rsplit_once('/') {
        Some((_, file_name)) => {
            if accessible(name_or_path, unistd::F_OK).is_ok() {
                return Some((name_or_path.into(), file_name));
            }
        }
        None => {
            for part in envs.get("PATH")?.split(PATH_SEP) {
                let path = format!("{}/{}", part, name_or_path);
                if accessible(&path, unistd::F_OK).is_ok() {
                    return Some((path.into(), name_or_path));
                }
            }
        }
    }
    None
}

/*
use core::fmt::Write;
struct RawStderr;

/// To help debugging, uncomment this section, use
/// like: `writeln!(RawStderr, "foo: {bar:x}");`
impl Write for RawStderr {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let _ = syscall::write(2, s.as_bytes());
        Ok(())
    }
}
*/

// i586: The dynamic and ld_entry argument is broken
#[cfg_attr(target_arch = "x86", expect(unused_variables))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn relibc_ld_so_start(
    sp: &'static mut Stack,
    ld_entry: usize,
    dynamic: *const Dyn,
) -> usize {
    // Relocate ourselves.
    //
    // This function is very delicate as it must **not** contain relocations itself. References to
    // external symbols **cannot** be made until `stage2()` so, this function might not be very
    // elegant.
    //
    // Until relocation is done `expect` may not be able to report panic.
    let mut at_phdr = None;
    let mut at_phnum = None;
    let mut at_phent = None;
    let mut at_base = None;
    let mut at_entry = None;
    for [kind, value] in unsafe { auxv_iter(sp.auxv().cast::<usize>()) } {
        match kind {
            AT_PHDR => at_phdr = Some(value as *const ProgramHeader),
            AT_PHNUM => at_phnum = Some(value),
            AT_PHENT => at_phent = Some(value),
            AT_BASE => at_base = Some(value),
            AT_ENTRY => at_entry = Some(value),
            _ => {}
        }
    }

    let at_phdr = at_phdr.expect("`AT_PHDR` must be present");
    let at_phnum = at_phnum.expect("`AT_PHNUM` must be present if `AT_PHDR` is");
    let at_phent = at_phent.expect("`AT_PHENT` must be present if `AT_PHDR` is");
    assert!(!at_phdr.is_null() && at_phnum != 0 && at_phent == size_of::<ProgramHeader>());
    let phdrs = unsafe { slice::from_raw_parts(at_phdr, at_phnum) };

    let at_entry = at_entry.expect("`AT_ENTRY` must be present");
    let at_base = at_base.unwrap_or_default();

    let self_base = if at_base != 0 {
        at_base
    } else {
        (at_phdr as usize)
            .checked_sub(core::mem::size_of::<FileHeader>())
            .expect("AT_PHDR underflow")
    };

    let ehdr = unsafe { &*(self_base as *const FileHeader) };
    let ph_off = usize::try_from(ehdr.e_phoff(NativeEndian)).expect("within bounds");
    let ph_num = usize::from(ehdr.e_phnum(NativeEndian));

    let my_phdrs = unsafe {
        slice::from_raw_parts(
            (self_base as *const u8).add(ph_off).cast::<ProgramHeader>(),
            ph_num,
        )
    };

    #[cfg(target_arch = "x86")]
    let dynamic = {
        let dyn_ph = my_phdrs
            .iter()
            .find(|ph| ph.p_type(NativeEndian) == elf::PT_DYNAMIC)
            .expect("PT_DYNAMIC not found");
        (self_base + usize::try_from(dyn_ph.p_vaddr(NativeEndian)).expect("always within bounds"))
            as *const Dyn
    };

    #[cfg(target_arch = "x86")]
    let ld_entry =
        self_base + usize::try_from(ehdr.e_entry(NativeEndian)).expect("always within bounds");

    let is_manual = at_entry == ld_entry; // Whether the dynamic linker was invoked as a command.

    let mut i = 0;
    let mut rela_ptr = None;
    let mut rela_len = None;
    let mut relr_ptr = None;
    let mut relr_len = None;
    let mut rel_ptr = None;
    let mut rel_len = None;
    loop {
        let entry = unsafe { &*dynamic.add(i) };
        let val = usize::try_from(entry.d_val(NativeEndian)).expect("within bounds");
        let ptr = val as *const u8;
        #[cfg(target_pointer_width = "32")]
        let d_tag = entry.d_tag(NativeEndian);
        #[cfg(target_pointer_width = "64")]
        let d_tag = entry.d_tag(NativeEndian) as u32;
        match d_tag {
            elf::DT_NULL => break,
            elf::DT_RELA => rela_ptr = Some(ptr.cast::<Rela>()),
            elf::DT_RELASZ => rela_len = Some(val / size_of::<Rela>()),
            elf::DT_RELAENT => {
                assert_eq!(val, size_of::<Rela>());
            }
            elf::DT_REL => rel_ptr = Some(ptr.cast::<Rel>()),
            elf::DT_RELSZ => rel_len = Some(val / size_of::<Rel>()),
            elf::DT_RELENT => {
                assert_eq!(val, size_of::<Rel>());
            }
            DT_RELR => relr_ptr = Some(ptr.cast::<Relr>()),
            DT_RELRSZ => relr_len = Some(val / size_of::<Relr>()),
            DT_RELRENT => {
                assert_eq!(val, size_of::<Relr>());
            }
            _ => {}
        }
        i += 1;
    }

    let dyns = unsafe { slice::from_raw_parts(dynamic, i) };

    unsafe fn get_array<'a, T>(
        ptr: Option<*const T>,
        len: Option<usize>,
        base_addr: usize,
    ) -> &'a [T] {
        if let Some(ptr) = ptr {
            let len = len.expect("dynamic entry was present without it's corresponding size");
            unsafe { slice::from_raw_parts(ptr.byte_add(base_addr), len) }
        } else {
            &[]
        }
    }

    // in i586, code must be mapped to absolute position, so unlocking PROT_WRITE is needed
    #[cfg(target_arch = "x86")]
    unsafe fn set_mprotect(phdrs: &[ProgramHeader], self_base: usize, force_write: bool) {
        use syscall::MapFlags;

        for ph in phdrs {
            if ph.p_type(NativeEndian) == elf::PT_LOAD {
                let vaddr =
                    usize::try_from(ph.p_vaddr(NativeEndian)).expect("always within bounds");
                let memsz =
                    usize::try_from(ph.p_memsz(NativeEndian)).expect("always within bounds");
                let flags = ph.p_flags(NativeEndian);

                let start = self_base + vaddr;
                let end = start + memsz;

                let start_aligned = start & !0xFFF;
                let end_aligned = (end + 0xFFF) & !0xFFF;

                let mut prot = MapFlags::empty();
                if flags & 1 != 0 {
                    prot |= MapFlags::PROT_EXEC;
                }
                if flags & 2 != 0 || force_write {
                    prot |= MapFlags::PROT_WRITE;
                }
                if flags & 4 != 0 {
                    prot |= MapFlags::PROT_READ;
                }

                let _ =
                    unsafe { syscall::mprotect(start_aligned, end_aligned - start_aligned, prot) };
            }
        }
    }

    fn do_relocs<'a, T>(relocs: &'a [T], self_base: usize)
    where
        Relocation: From<&'a T>,
    {
        for reloc in relocs {
            let reloc: Relocation = reloc.into();
            let ptr = (reloc.offset + self_base) as *mut usize;
            if reloc.kind == RelocationKind::RELATIVE {
                unsafe { *ptr = self_base + reloc.addend.unwrap_or_default() };
            }
        }
    }

    let rela = unsafe { get_array::<Rela>(rela_ptr, rela_len, self_base) };
    let rel = unsafe { get_array::<Rel>(rel_ptr, rel_len, self_base) };

    #[cfg(target_arch = "x86")]
    unsafe {
        set_mprotect(my_phdrs, self_base, true);
    }

    do_relocs(rela, self_base);
    do_relocs(rel, self_base);

    unsafe {
        let relr = get_array(relr_ptr, relr_len, self_base);
        apply_relr(self_base as *const u8, relr);

        #[cfg(target_arch = "x86")]
        set_mprotect(my_phdrs, self_base, false);
    }

    let mut base_addr = None;
    if !is_manual {
        // if we are not running in manual mode, then the main
        // program is already loaded by the kernel and we want
        // to use it. on redox, we treat it the same.
        for ph in phdrs.iter() {
            if ph.p_type(NativeEndian) == elf::PT_PHDR {
                assert!(base_addr.is_none(), "`PT_PHDR` cannot occur more than once");
                base_addr = Some(unsafe {
                    phdrs
                        .as_ptr()
                        .cast::<u8>()
                        .sub(usize::try_from(ph.p_vaddr(NativeEndian)).expect("within bounds"))
                } as usize);
            }
        }
    }

    stage2(sp, self_base, is_manual, base_addr, dyns, my_phdrs)
}

fn stage2(
    sp: &'static mut Stack,
    self_base: usize,
    is_manual: bool,
    base_addr: Option<usize>,
    my_dyns: &'static [Dyn],
    my_phdrs: &'static [ProgramHeader],
) -> usize {
    // Setup TCB for ourselves.
    unsafe {
        #[cfg(target_os = "redox")]
        let auxv = sp.auxv().cast();
        #[cfg(target_os = "redox")]
        let thr_fd = crate::platform::get_auxv_raw(auxv, redox_rt::auxv_defs::AT_REDOX_THR_FD)
            .expect("no thread fd present");

        #[cfg(target_os = "redox")]
        {
            if redox_rt::current_filetable().fd().is_none() {
                let filetable_fd = crate::platform::get_auxv_raw(
                    sp.auxv().cast(),
                    redox_rt::auxv_defs::AT_REDOX_FILETABLE_FD,
                )
                .expect("no filetable fd present");
                let filetable_guard = redox_rt::proc::FdGuard::new(filetable_fd)
                    .to_upper()
                    .expect("failed to move filetable fd to upper table");
                redox_rt::current_filetable()
                    .init_from_fd(filetable_guard)
                    .expect("failed to initialize FILETABLE");
            }
        }

        let tcb = Tcb::new(0).expect("[ld.so]: failed to allocate bootstrap TCB");
        tcb.activate(
            #[cfg(target_os = "redox")]
            Some(
                redox_rt::proc::FdGuard::new(thr_fd)
                    .to_upper()
                    .expect("failed to move thread fd to upper table"),
            ),
        );
        #[cfg(target_os = "redox")]
        {
            let proc_fd =
                crate::platform::get_auxv_raw(auxv, redox_rt::auxv_defs::AT_REDOX_PROC_FD)
                    .expect("no proc fd present");

            let ns_fd = crate::platform::get_auxv_raw(auxv, redox_rt::auxv_defs::AT_REDOX_NS_FD)
                .filter(|&fd| fd != usize::MAX)
                .map(|fd| {
                    redox_rt::proc::FdGuard::new(fd)
                        .to_upper()
                        .expect("failed to move ns fd to upper table")
                });

            redox_rt::initialize(
                redox_rt::proc::FdGuard::new(proc_fd)
                    .to_upper()
                    .expect("failed to move proc fd to upper table"),
                ns_fd,
            );
            redox_rt::signal::setup_sighandler(&tcb.os_specific, true);
        }
    }

    // We get the arguments, the environment, and the auxilary vector
    let (argv, envs, auxv) = unsafe {
        let argv_start = sp.argv_raw() as *mut usize;
        let (argv, argv_end) = get_argv(argv_start);
        let (envs, envs_end) = get_env(argv_end.add(1));
        let auxv = get_auxvs(envs_end.add(1));
        (argv, envs, auxv)
    };

    unsafe {
        crate::platform::OUR_ENVIRON.unsafe_set(
            envs.iter()
                .map(|(k, v)| {
                    let mut var = Vec::with_capacity(k.len() + v.len() + 2);
                    var.extend(k.as_bytes());
                    var.push(b'=');
                    var.extend(v.as_bytes());
                    var.push(b'\0');
                    let mut var = var.into_boxed_slice();
                    let ptr = var.as_mut_ptr();
                    core::mem::forget(var);
                    ptr.cast()
                })
                .chain(core::iter::once(core::ptr::null_mut()))
                .collect::<Vec<_>>(),
        );
    }

    #[cfg_attr(not(target_os = "redox"), expect(unused_variables))]
    let (rdebug_addr, my_link) = {
        let mut guard = _r_debug.lock();
        guard.r_ldbase = self_base;
        let link = guard.insert(
            self_base,
            &(c"/lib/libc.so.6".into()),
            my_dyns.as_ptr().addr(),
        );
        (&raw const *guard, link)
    };

    #[cfg(target_os = "redox")]
    let _ = redox_rt::signal::set_rdebug(rdebug_addr.addr());

    let name_or_path = if is_manual {
        // ld.so is run directly by user and not via execve() or similar systemcall
        println!("argv: {:#?}", argv);
        println!("envs: {:#?}", envs);
        println!("auxv: {:#x?}", auxv);

        if sp.argc() < 2 {
            eprintln!("ld.so [executable] [arguments...]");
            unistd::_exit(1);
        }
        unsafe { adjust_stack(sp) };
        argv[1].clone()
    } else {
        argv[0].clone()
    };

    {
        let name = name_or_path.split('/').next_back();
        let level = envs.get(RELIBC_LOG_ENV_VAR_STR).map(String::as_str);
        if crate::platform::logger::init_inner(level, name).is_err() {
            log::error!("Logger has already been initialised");
        }
    }

    // TODO: Fix memory leak, although minimal.
    #[cfg(target_os = "redox")]
    unsafe {
        crate::platform::init_inner(auxv);
    }

    let Some((path, _name)) = resolve_path_name(&name_or_path, &envs) else {
        eprintln!("[ld.so]: failed to locate '{name_or_path}'");
        unistd::_exit(1);
    };

    let config = Config::from_env(&envs);
    if config.debug_flags.contains(DebugFlags::LOAD) {
        eprintln!("[ld.so]: relocated self at {self_base:#x}!");
        if let Some(base_addr) = base_addr {
            eprintln!("[ld.so]: executable has been already loaded at {base_addr:#x?}");
        }
    }

    let mut linker = Linker::new(
        Me {
            base: self_base as *const u8,
            phdrs: my_phdrs,
            dyns: my_dyns,
            link: Some(my_link),
            mmap_symbols: None,
        },
        config,
    );
    linker.load_my_symbols();
    let (entry, new_objects) = match linker.load_program(&path, base_addr) {
        Ok(entry) => entry,
        Err(err) => {
            eprintln!("[ld.so]: failed to link '{path}': {err:?}");
            eprintln!("[ld.so]: enable debug output with `LD_DEBUG=all` for more information");
            unistd::_exit(1);
        }
    };
    if let Some(tcb) = unsafe { Tcb::current() } {
        tcb.linker_ptr = Box::into_raw(Box::new(Mutex::new(linker)));
    }
    unsafe {
        crate::start::init_argv_and_environ(sp);
    }
    for obj in new_objects {
        obj.run_init();
    }
    if is_manual {
        eprintln!("[ld.so]: entry '{path}': {entry:#x}");
    }
    entry
}
