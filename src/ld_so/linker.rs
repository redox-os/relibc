use alloc::{
    borrow::Cow,
    collections::BTreeMap,
    string::{String, ToString},
    sync::{Arc, Weak},
    vec::Vec,
};
use object::elf;
#[cfg(not(target_arch = "x86"))]
use object::{
    NativeEndian,
    read::elf::{Rela as _, Sym},
};

use core::ptr;

use crate::{
    c_str::{CStr, CString},
    error::Errno,
    header::{
        dl_tls::{__tls_get_addr, dl_tls_index},
        dlfcn::Dl_info_t,
        fcntl,
        link::{dl_iterate_phdr_callback, dl_phdr_info},
        sys_mman,
        unistd::F_OK,
    },
    ld_so::{
        debug::LinkMapGuard,
        dso::{Dyn, ElfFile, MemoryMapHandle, SymbolBinding},
    },
    out::Out,
    platform::{
        Pal, Sys,
        types::{c_int, c_void},
    },
    sync::rwlock::RwLock,
};

#[cfg(not(target_arch = "x86"))]
use crate::{ld_so::dso::resolve_sym, platform::types::c_uint};

#[cfg(not(target_arch = "x86"))]
use super::dso::Rela;
use super::{
    PATH_SEP,
    access::accessible,
    debug::{_dl_debug_state, _r_debug, RTLDState},
    dso::{DSO, ProgramHeader},
    tcb::{Master, Tcb},
};

#[derive(Debug, Copy, Clone)]
pub enum DlError {
    /// Failed to locate the requested DSO.
    NotFound,
    /// The DSO is malformed somehow.
    Malformed,
    /// Invalid DSO handle.
    InvalidHandle,
    /// Out of memory.
    Oom,
}

impl DlError {
    /// Returns a human-readable, null-terminated C string describing the error.
    pub const fn repr(&self) -> &'static core::ffi::CStr {
        match self {
            DlError::NotFound => {
                c"Failed to locate the requested DSO. Set `LD_DEBUG=all` for more information."
            }

            DlError::Malformed => {
                c"The DSO is malformed somehow. Set `LD_DEBUG=all` for more information."
            }

            DlError::InvalidHandle => {
                c"Invalid DSO handle. Set `LD_DEBUG=all` for more information."
            }

            DlError::Oom => c"Out of memory.",
        }
    }
}

pub type Result<T> = core::result::Result<T, DlError>;

pub(super) static GLOBAL_SCOPE: RwLock<Scope> = RwLock::new(Scope::global());

struct MmapFile {
    fd: i32,
    ptr: *mut c_void,
    size: usize,
}

impl MmapFile {
    fn open(path: CStr, oflag: c_int) -> core::result::Result<Self, Errno> {
        let fd = Sys::open(path, oflag, 0 /* mode */)?;
        let mut stat = crate::header::sys_stat::stat::default();
        Sys::fstat(fd, Out::from_mut(&mut stat))?;

        Self::from_fd(
            fd,
            usize::try_from(stat.st_size).expect("st_size should be a positive value"),
        )
    }

    fn from_fd(fd: i32, size: usize) -> core::result::Result<Self, Errno> {
        let ptr = unsafe {
            Sys::mmap(
                ptr::null_mut(),
                size,
                sys_mman::PROT_READ,
                sys_mman::MAP_PRIVATE,
                fd,
                0,
            )
        }?;

        Ok(Self { fd, ptr, size })
    }

    fn anonymous(size: usize) -> core::result::Result<Self, Errno> {
        let ptr = unsafe {
            Sys::mmap(
                ptr::null_mut(),
                size,
                sys_mman::PROT_READ | sys_mman::PROT_WRITE,
                sys_mman::MAP_PRIVATE | sys_mman::MAP_ANONYMOUS,
                -1,
                0,
            )
        }?;

        Ok(Self { fd: -1, ptr, size })
    }

    fn data(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr.cast::<u8>(), self.size) }
    }

    #[expect(clippy::mut_from_ref)]
    fn as_mut_slice(&self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr.cast::<u8>(), self.size) }
    }
}

impl Drop for MmapFile {
    fn drop(&mut self) {
        unsafe {
            Sys::munmap(self.ptr, self.size).unwrap();
            if self.fd != -1 {
                Sys::close(self.fd).unwrap();
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Symbol<'a> {
    pub name: &'a str,
    pub value: usize,
    pub base: usize,
    pub size: usize,
    pub sym_type: u8,
}

impl Symbol<'_> {
    pub fn as_ptr(&self) -> *mut c_void {
        (self.base + self.value) as *mut c_void
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq)]
pub enum Resolve {
    /// Resolve all undefined symbols immediately.
    #[cfg_attr(not(target_arch = "x86_64"), default)]
    Now,
    /// Perform lazy binding (i.e. symbols will be resolved when they are first
    /// used).
    #[cfg_attr(target_arch = "x86_64", default)]
    Lazy,
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum ScopeKind {
    Global,
    Local,
}

pub enum Scope {
    /// The global scope initially contains the main program and all of its
    /// dependencies. Additional objects will be added to this scope via
    /// `dlopen(2)` if the `RTLD_GLOBAL` flag is set.
    Global { objs: Vec<Weak<DSO>> },
    Local {
        owner: Option<Weak<DSO>>,
        objs: Vec<Arc<DSO>>,
    },
}

impl Scope {
    #[inline]
    const fn global() -> Self {
        Self::Global { objs: Vec::new() }
    }

    #[inline]
    const fn local() -> Self {
        Self::Local {
            owner: None,
            objs: Vec::new(),
        }
    }

    fn set_owner(&mut self, obj: Weak<DSO>) {
        match self {
            Self::Global { .. } => panic!("attempted to set global scope owner"),
            Self::Local { owner, .. } => {
                assert!(owner.is_none(), "attempted to change local scope owner");
                *owner = Some(obj);
            }
        }
    }

    fn add(&mut self, target: &Arc<DSO>) {
        match self {
            Self::Global { objs } => {
                let target = Arc::downgrade(target);
                for obj in objs.iter() {
                    if Weak::ptr_eq(obj, &target) {
                        return;
                    }
                }

                objs.push(target);
            }

            Self::Local { objs, .. } => {
                for obj in objs.iter() {
                    if Arc::ptr_eq(obj, target) {
                        return;
                    }
                }

                objs.push(target.clone());
            }
        }
    }

    pub(super) fn get_sym<'a>(
        &self,
        name: &'a str,
    ) -> Option<(Symbol<'a>, SymbolBinding, Arc<DSO>)> {
        self._get_sym(name, 0)
    }

    pub(super) fn _get_sym<'a>(
        &self,
        name: &'a str,
        skip: usize,
    ) -> Option<(Symbol<'a>, SymbolBinding, Arc<DSO>)> {
        let mut res = None;

        let get_sym = |obj: Arc<DSO>| {
            if let Some((sym, binding)) = obj.get_sym(name) {
                if binding.is_global() {
                    return Some((sym, binding, obj.clone()));
                }

                res = Some((sym, binding, obj.clone()));
            }

            None
        };

        match self {
            Self::Global { objs } => objs
                .iter()
                .skip(skip)
                .map(|o| o.upgrade().unwrap())
                .find_map(get_sym),
            Self::Local { owner, objs } => {
                let owner = owner
                    .as_ref()
                    .expect("local scope without owner")
                    .upgrade()
                    .expect("local scope owner was dropped");

                core::iter::once(owner)
                    .chain(objs.iter().cloned())
                    .skip(skip)
                    .find_map(get_sym)
            }
        }
        .or(res)
    }

    fn copy_into(&self, other: &mut Self) {
        match (self, other) {
            (Self::Local { owner, objs }, Self::Global { objs: other_objs }) => {
                // FIXME: may have duplicates
                let owner = owner.as_ref().expect("local scope without owner");
                other_objs.push(owner.clone());
                other_objs.extend(objs.iter().map(Arc::downgrade));
            }

            _ => unreachable!(),
        }
    }

    fn debug(&self) {
        match self {
            Self::Global { objs } => {
                eprintln!(
                    "[@global] {:?}",
                    objs.iter()
                        .map(|x| x.upgrade().unwrap().name.clone())
                        .collect::<Vec<_>>()
                );
            }

            Self::Local { owner, objs } => {
                let owner = owner.as_ref().unwrap().upgrade().unwrap();
                eprintln!(
                    "[{}] {:?}",
                    owner.name,
                    objs.iter().map(|x| x.name.clone()).collect::<Vec<_>>()
                )
            }
        }
    }
}

bitflags::bitflags! {
    #[derive(Debug, Default)]
    pub struct DebugFlags: u32 {
        /// Display what objects and where they are being loaded.
        const LOAD = 1 << 1;
        /// Display library search paths.
        const SEARCH = 1 << 2;
        /// Display scope information.
        const SCOPES = 1 << 3;
        /// Load debugging symbols into memory.
        const SYMBOLS = 1 << 4;
    }
}

#[derive(Default)]
pub struct Config {
    pub debug_flags: DebugFlags,
    library_path: Option<String>,
    /// Resolve symbols at program startup.
    bind_now: bool,
}

impl Config {
    pub fn from_env(env: &BTreeMap<String, String>) -> Self {
        let debug_flags = env
            .get("LD_DEBUG")
            .map(|value| {
                let mut flags = DebugFlags::empty();
                for opt in value.split(',') {
                    flags |= match opt {
                        "load" => DebugFlags::LOAD,
                        "search" => DebugFlags::SEARCH,
                        "scopes" => DebugFlags::SCOPES,
                        "symbols" => DebugFlags::SYMBOLS,
                        "all" => DebugFlags::all(),
                        _ => {
                            eprintln!("[ld.so]: unknown debug flag '{}'", opt);
                            DebugFlags::empty()
                        }
                    };
                }

                flags
            })
            .unwrap_or(DebugFlags::empty());
        Self {
            debug_flags,
            library_path: env.get("LD_LIBRARY_PATH").cloned(),
            bind_now: env
                .get("LD_BIND_NOW")
                .map(|value| !value.is_empty())
                .unwrap_or_default(),
        }
    }
}

pub struct Me {
    pub base: *const u8,
    pub phdrs: &'static [ProgramHeader],
    pub dyns: &'static [Dyn],
    pub link: Option<LinkMapGuard>,
    pub mmap_symbols: Option<MemoryMapHandle>,
}

pub struct Linker {
    config: Config,

    me: Me,

    next_object_id: usize,
    next_tls_module_id: usize,
    tls_size: usize,
    objects: BTreeMap<usize, Arc<DSO>>,
    name_to_object_id_map: BTreeMap<String, usize>,
}

const ROOT_ID: usize = 1;

impl Linker {
    pub fn new(me: Me, config: Config) -> Self {
        Self {
            me,
            config,
            next_object_id: ROOT_ID,
            next_tls_module_id: 1,
            tls_size: 0,
            objects: BTreeMap::new(),
            name_to_object_id_map: BTreeMap::new(),
        }
    }

    pub fn load_program(&mut self, path: &str, base_addr: Option<usize>) -> Result<usize> {
        let (dso, new_objects) = self.load_object(
            path,
            None,
            base_addr,
            false,
            if self.config.bind_now {
                Resolve::Now
            } else {
                Resolve::default()
            },
            ScopeKind::Global,
        )?;
        for obj in new_objects {
            Self::run_init(&obj);
        }
        Ok(dso.entry_point)
    }

    pub fn load_library(
        &mut self,
        name: Option<&str>,
        resolve: Resolve,
        scope: ScopeKind,
        noload: bool,
    ) -> Result<(Arc<DSO>, Vec<Arc<DSO>>)> {
        log::trace!(
            "[ld.so] load_library(name={:?}, resolve={:#?}, scope={:#?}, noload={})",
            name,
            resolve,
            scope,
            noload
        );

        let (object, new_objects) = match name {
            Some(name) => {
                if let Some(id) = self.name_to_object_id_map.get(name) {
                    let obj = self.objects.get(id).unwrap();

                    // We may be upgrading the object from a local scope to the
                    // global scope.
                    if scope == ScopeKind::Global {
                        if self.config.debug_flags.contains(DebugFlags::SCOPES) {
                            eprintln!("[ld.so]: moving {} into the global scope", obj.name);
                        }

                        {
                            let mut global_scope = GLOBAL_SCOPE.write();
                            obj.scope().copy_into(&mut global_scope);
                        }
                        self.scope_debug();
                    }
                    Ok((obj.clone(), Vec::new()))
                } else if !noload {
                    let parent_runpath = self
                        .objects
                        .get(&ROOT_ID)
                        .and_then(|parent| parent.runpath())
                        .map(|s| s.to_string());

                    self.load_object(
                        name,
                        parent_runpath.as_deref(),
                        None,
                        true,
                        if self.config.bind_now {
                            Resolve::Now
                        } else {
                            resolve
                        },
                        scope,
                    )
                } else {
                    Err(DlError::NotFound)
                }
            }

            None => match self.objects.get(&ROOT_ID) {
                Some(obj) => Ok((obj.clone(), Vec::new())),
                None => Err(DlError::NotFound),
            },
        }?;

        if resolve == Resolve::Now || self.config.bind_now {
            self.promote_bind_now(&object)?;
        }

        Ok((object, new_objects))
    }

    pub fn get_sym(&self, handle: Option<&DSO>, name: &str) -> Option<*mut c_void> {
        let guard;

        if let Some(handle) = handle {
            handle.scope()
        } else {
            guard = GLOBAL_SCOPE.read();
            &guard
        }
        .get_sym(name)
        .map(|(symbol, _, obj)| {
            if symbol.sym_type != elf::STT_TLS {
                symbol.as_ptr()
            } else {
                let mut tls_index = dl_tls_index {
                    ti_module: obj.tls_module_id,
                    ti_offset: symbol.value,
                };

                unsafe { __tls_get_addr(&raw mut tls_index) }
            }
        })
    }

    pub fn dladdr(&self, addr: *const c_void, info: Option<&mut Dl_info_t>) -> bool {
        let addr_val = addr as usize;

        let Some(obj) = self.objects.values().find(|obj| obj.is_in_range(addr_val)) else {
            return false;
        };

        let Some(info) = info else {
            return true;
        };

        info.dli_fname = obj.path_c.as_ptr();
        info.dli_fbase = obj.base as *mut c_void;

        if let Some((sym_name, sym_addr)) = obj.find_sym(addr_val) {
            info.dli_sname = sym_name;
            info.dli_saddr = sym_addr as *mut c_void;
        } else {
            info.dli_sname = ptr::null();
            info.dli_saddr = ptr::null_mut();
        }

        true
    }

    pub unsafe fn dl_iterate_phdr(
        &self,
        callback: dl_iterate_phdr_callback,
        data: *mut c_void,
    ) -> c_int {
        let Some(cb) = callback else {
            return 0;
        };
        for obj in self.objects.values() {
            let mut info = dl_phdr_info {
                dlpi_addr: if obj.pie { obj.base as usize } else { 0 },
                dlpi_name: obj.path_c.as_ptr(),
                dlpi_phdr: obj.phdrs,
                dlpi_phnum: obj.phnum as u16,
                // TODO
                dlpi_adds: 0,
                dlpi_subs: 0,
                dlpi_tls_modid: 0,
                dlpi_tls_data: ptr::null_mut(),
            };

            let res = unsafe { cb(&raw mut info, core::mem::size_of::<dl_phdr_info>(), data) };

            if res != 0 {
                return res;
            }
        }

        0
    }

    pub fn unload(&mut self, obj: Arc<DSO>) {
        if !obj.dlopened {
            return;
        }

        log::trace!(
            "[ld.so] unloading {} (sc={}, wc={})",
            obj.name,
            Arc::strong_count(&obj),
            Arc::weak_count(&obj)
        );

        // One for the reference we have and the other for the one in the
        // objects map.
        if Arc::strong_count(&obj) == 2 {
            // Remove from the global scope.
            match *GLOBAL_SCOPE.write() {
                Scope::Global { ref mut objs } => {
                    objs.retain(|o| !Weak::ptr_eq(o, &Arc::downgrade(&obj)));
                }

                _ => unreachable!(),
            }

            let _ = self.objects.remove(&obj.id).unwrap();
            for dep in obj.dependencies() {
                if let Some(name) = self.name_to_object_id_map.get(*dep)
                    && let Some(object_name) = self.objects.get(name)
                {
                    self.unload(object_name.clone());
                }
            }
            self.name_to_object_id_map.remove(&obj.name);
            assert!(Arc::strong_count(&obj) == 1);
            drop(obj);
        }

        // obj is dropped here.
    }

    pub fn fini(&self) {
        for obj in self.objects.values() {
            unsafe {
                obj.run_fini();
            }
        }
    }

    fn load_object(
        &mut self,
        path: &str,
        runpath: Option<&str>,
        base_addr: Option<usize>,
        dlopened: bool,
        resolve: Resolve,
        scope: ScopeKind,
    ) -> Result<(Arc<DSO>, Vec<Arc<DSO>>)> {
        let resolve = if cfg!(target_arch = "x86_64") {
            resolve
        } else {
            // Lazy binding is not currently supported on non-x86_64 architectures.
            Resolve::Now
        };

        _r_debug.lock().state = RTLDState::RtAdd;
        _dl_debug_state();

        let mut new_objects = Vec::new();
        let mut objects_data = Vec::new();
        let mut tcb_masters = Vec::new();
        let loaded_dso = self.load_objects_recursive(
            path,
            runpath,
            base_addr,
            dlopened,
            &mut new_objects,
            &mut objects_data,
            &mut tcb_masters,
            None,
            scope,
        )?;

        unsafe {
            if !dlopened {
                #[cfg(target_os = "redox")]
                let (tcb, old_tcb, thr_fd) = {
                    use redox_rt::signal::tmp_disable_signals;

                    let old_tcb = Tcb::current().expect("failed to get bootstrap TCB");
                    let thr_fd = (&mut *old_tcb.os_specific.thr_fd.get())
                        .take()
                        .expect("no thread FD present");
                    let new_tcb = Tcb::new(self.tls_size)?; // This actually allocates TCB, TLS and ABI page.

                    // Stash
                    let new_tls_end = new_tcb.generic.tls_end;
                    let new_tls_len = new_tcb.generic.tls_len;
                    let new_tcb_ptr = new_tcb.generic.tcb_ptr;
                    let new_tcb_len = new_tcb.generic.tcb_len;

                    // Unmap just the TCB page.
                    Sys::munmap(
                        core::ptr::from_mut::<Tcb>(new_tcb).cast::<c_void>(),
                        syscall::PAGE_SIZE,
                    )
                    .unwrap();

                    let new_addr = ptr::addr_of!(*new_tcb) as usize;

                    assert_eq!(
                        syscall::syscall5(
                            syscall::SYS_MREMAP,
                            core::ptr::from_mut::<Tcb>(old_tcb) as usize,
                            syscall::PAGE_SIZE,
                            new_addr,
                            syscall::PAGE_SIZE,
                            (syscall::MremapFlags::FIXED | syscall::MremapFlags::KEEP_OLD).bits()
                                | (syscall::MapFlags::PROT_READ | syscall::MapFlags::PROT_WRITE)
                                    .bits(),
                        )
                        .expect("mremap: failed to alias TCB"),
                        new_addr,
                    );
                    // XXX: New TCB is now at the same physical address as the old TCB.

                    let _guard = tmp_disable_signals();
                    // Restore
                    new_tcb.generic.tls_end = new_tls_end;
                    new_tcb.generic.tls_len = new_tls_len;
                    new_tcb.generic.tcb_ptr = new_tcb_ptr;
                    new_tcb.generic.tcb_len = new_tcb_len;

                    drop(_guard);
                    (
                        new_tcb,
                        core::ptr::from_mut::<Tcb>(old_tcb).cast::<c_void>(),
                        thr_fd,
                    )
                };

                #[cfg(not(target_os = "redox"))]
                let tcb = Tcb::new(self.tls_size)?;

                // We are now loading the main program or its dependencies. The TLS for all initially
                // loaded objects reside in the static TLS block. Depending on the architecture, the
                // static TLS block is either placed before the TP or after the TP.
                //
                // Setup the DTVs.
                tcb.setup_dtv(tcb_masters.len());

                for obj in new_objects.iter() {
                    if obj.tls_module_id == 0 {
                        // No TLS for this object.
                        continue;
                    }

                    let dtv_idx = obj.tls_module_id - 1;

                    if cfg!(any(target_arch = "x86", target_arch = "x86_64")) {
                        // Below the TP
                        tcb.dtv_mut()[dtv_idx] = tcb.tls_end.sub(obj.tls_offset);
                    } else {
                        // FIMXE(andypython): Make it above the TP
                        //
                        // tcb.dtv_mut().unwrap()[obj.tls_module_id - 1] =
                        //     tcb_ptr.add(1).cast::<u8>().add(obj.tls_offset);
                        //
                        // FIXME(andypython): https://gitlab.redox-os.org/redox-os/relibc/-/merge_requests/570#note_35788
                        let tls_start = tcb.tls_end.sub(tcb.tls_len);
                        tcb.dtv_mut()[dtv_idx] = tls_start.add(obj.tls_offset);
                    }
                }

                tcb.append_masters(tcb_masters);
                // Copy the master data into the static TLS block.
                tcb.copy_masters().map_err(|_| DlError::Malformed)?;
                tcb.activate(
                    #[cfg(target_os = "redox")]
                    Some(thr_fd),
                );

                #[cfg(target_os = "redox")]
                {
                    // Unmap the old TCB.
                    Sys::munmap(old_tcb, syscall::PAGE_SIZE).unwrap();
                }
            } else {
                let tcb = Tcb::current().expect("failed to get current tcb");

                // TLS variables for dlopen'ed objects are lazily allocated in `__tls_get_addr`.
                tcb.append_masters(tcb_masters);
            }
        }

        for (i, obj) in new_objects.iter().enumerate() {
            obj.relocate(objects_data[i].as_deref(), resolve).unwrap();
        }

        for obj in &new_objects {
            // SAFETY: `obj` and its dependencies have been successfuly loaded.
            unsafe {
                obj.mark_ready();
            }
            self.register_object(obj.clone());
        }

        _r_debug.lock().state = RTLDState::RtConsistent;
        _dl_debug_state();

        Ok((loaded_dso, new_objects))
    }

    fn register_object(&mut self, obj: Arc<DSO>) {
        self.name_to_object_id_map.insert(obj.name.clone(), obj.id);
        self.objects.insert(obj.id, obj);
    }

    pub fn load_my_symbols(&mut self) {
        if !self.config.debug_flags.contains(DebugFlags::SYMBOLS) {
            return;
        }
        let file = self
            .search_object("/lib/libc.so.6", None)
            .ok()
            .and_then(|s| self.read_file(&s).ok());
        if let Some(data) = file.as_ref().map(|s| s.data())
            && let Some(link) = self.me.link.as_mut()
            && let Ok(elf) = ElfFile::parse(data)
        {
            self.me.mmap_symbols = DSO::map_debug_symbols_raw(link, &elf, data)
        }
    }

    /// Loads the specified object and all of its dependencies.
    ///
    /// `new_objects` contains any new objects that were loaded. Order is
    /// reverse of how the scope is populated.
    ///
    /// The scope is populated such that the loaded objects are in breadth-first
    /// order. This means that first the requested object is added to the scope,
    /// and then its dependencies are added in the order of their respective
    /// `DT_NEEDED` entries in the requested object. This is done recursively
    /// until all dependencies have been loaded.
    ///
    /// If a dependency has already been loaded, it is *not* added to the scope
    /// nor to `new_objects`.
    #[expect(clippy::too_many_arguments)]
    fn load_objects_recursive(
        &mut self,
        name: &str,
        parent_runpath: Option<&str>,
        base_addr: Option<usize>,
        dlopened: bool,
        new_objects: &mut Vec<Arc<DSO>>,
        objects_data: &mut Vec<Option<Vec<ProgramHeader>>>,
        tcb_masters: &mut Vec<Master>,
        // Scope of the object that caused this object to be loaded.
        dependent_scope: Option<&mut Scope>,
        scope_kind: ScopeKind,
    ) -> Result<Arc<DSO>> {
        // fixme: double lookup slow
        if let Some(id) = self.name_to_object_id_map.get(name) {
            if let Some(obj) = self.objects.get(id) {
                if let Some(scope) = dependent_scope {
                    scope.add(obj);
                    if scope_kind == ScopeKind::Global {
                        GLOBAL_SCOPE.write().add(obj);
                    }
                } else if scope_kind == ScopeKind::Global {
                    GLOBAL_SCOPE.write().add(obj);
                }
                return Ok(obj.clone());
            }
        } else if let Some(obj) = new_objects.iter().find(|o| o.name == name) {
            if let Some(scope) = dependent_scope {
                scope.add(obj);
                if scope_kind == ScopeKind::Global {
                    GLOBAL_SCOPE.write().add(obj);
                }
            } else if scope_kind == ScopeKind::Global {
                GLOBAL_SCOPE.write().add(obj);
            }
            return Ok(obj.clone());
        }

        let debug = self.config.debug_flags.contains(DebugFlags::LOAD);
        let load_symbols = self.config.debug_flags.contains(DebugFlags::SYMBOLS);

        if name == "libc.so.6" || name == "libc.so" || name == "/lib/libc.so.1" {
            let (me, master) = DSO::from_raw(
                self.me.base,
                self.me.dyns,
                self.me.phdrs,
                self.next_object_id,
                self.next_tls_module_id,
                self.tls_size.next_multiple_of(16),
                self.me.link.take(),
                self.me.mmap_symbols.take(),
            );

            if debug {
                let bounds = me.find_bounds(self.me.phdrs);

                eprintln!(
                    "[ld.so]: loading object: libc.so.6 (aka. ld.so) at {:#x}:{:#x} (pie: {})",
                    bounds.0, bounds.1, me.pie,
                );
            }

            self.tls_size = master.offset;
            self.next_tls_module_id += 1;
            self.next_object_id += 1;

            let obj = Arc::new(me);

            tcb_masters.push(master);
            objects_data.push(None);
            new_objects.push(obj.clone());

            if let Some(dependent_scope) = dependent_scope {
                match scope_kind {
                    ScopeKind::Local => dependent_scope.add(&obj),
                    ScopeKind::Global => GLOBAL_SCOPE.write().add(&obj),
                }
            } else if let ScopeKind::Global = scope_kind {
                GLOBAL_SCOPE.write().add(&obj);
            }

            let mut scope = Scope::local();
            scope.set_owner(Arc::downgrade(&obj));
            obj.scope.call_once(|| scope);

            return Ok(obj);
        }

        let path = self.search_object(name, parent_runpath)?;
        let file = self.read_file(&path)?;
        let data = file.data();
        let (obj, tcb_master, elf) = DSO::new(
            &path,
            data,
            base_addr,
            dlopened,
            load_symbols,
            self.next_object_id,
            self.next_tls_module_id,
            // Ensure TLS is aligned to 16 bytes for SSE
            self.tls_size.next_multiple_of(16),
        )
        .map_err(|err| {
            if debug {
                eprintln!("[ld.so]: failed to load '{}': {}", name, err)
            }

            DlError::Malformed
        })?;

        if debug {
            eprintln!(
                "[ld.so]: loading object: {} at {:#x}:{:#x} (pie: {})",
                name,
                obj.mmap.as_ref().unwrap().as_ptr() as usize,
                obj.mmap.as_ref().unwrap().as_ptr() as usize + obj.mmap.as_ref().unwrap().size(),
                obj.pie,
            );
        }

        self.next_object_id += 1;

        if let Some(master) = tcb_master {
            if !dlopened {
                self.tls_size = master.offset; // => aligned ph.p_memsz
            }

            tcb_masters.push(master);
            self.next_tls_module_id += 1;
        }

        let runpath = obj.runpath().map(|s| s.to_string());

        let obj = Arc::new(obj);
        let mut scope = Scope::local();

        if let Some(dependent_scope) = dependent_scope {
            dependent_scope.add(&obj);
            if scope_kind == ScopeKind::Global {
                GLOBAL_SCOPE.write().add(&obj);
            }
        } else if let ScopeKind::Global = scope_kind {
            GLOBAL_SCOPE.write().add(&obj);
        }

        for dep_name in obj.dependencies() {
            self.load_objects_recursive(
                dep_name,
                runpath.as_deref(),
                None,
                dlopened,
                new_objects,
                objects_data,
                tcb_masters,
                Some(&mut scope),
                scope_kind,
            )?;
        }

        objects_data.push(Some(elf));
        new_objects.push(obj.clone());

        scope.set_owner(Arc::downgrade(&obj));
        obj.scope.call_once(|| scope);

        Ok(obj)
    }

    fn search_object<'a>(
        &self,
        name: &'a str,
        parent_runpath: Option<&str>,
    ) -> Result<Cow<'a, str>> {
        let debug = self.config.debug_flags.contains(DebugFlags::SEARCH);
        if debug {
            eprintln!("[ld.so]: looking for '{}'", name);
        }

        if name.contains('/') && accessible(name, F_OK).is_ok() {
            if debug {
                eprintln!("[ld.so]: found at '{}'!", name);
            }
            return Ok(name.into());
        } else {
            let mut search_paths = Vec::new();
            if let Some(runpath) = parent_runpath {
                search_paths.extend(runpath.split(PATH_SEP));
            }
            if let Some(ld_path) = self.config.library_path.as_ref() {
                search_paths.extend(ld_path.split(PATH_SEP));
            }
            search_paths.push("/lib");
            for part in search_paths.iter() {
                let full_path = format!("{}/{}", part, name);
                if debug {
                    eprintln!("[ld.so]: trying path '{}'", full_path);
                }
                if accessible(&full_path, F_OK).is_ok() {
                    if debug {
                        eprintln!("[ld.so]: found at '{}'!", full_path);
                    }
                    return Ok(full_path.into());
                }
            }
        }

        if debug {
            eprintln!("[ld.so]: failed to locate '{}'", name);
        }

        Err(DlError::NotFound)
    }

    fn read_file(&self, path: &str) -> Result<MmapFile> {
        let debug = self.config.debug_flags.contains(DebugFlags::SEARCH);

        let path_c = CString::new(path).map_err(|err| {
            if debug {
                eprintln!("[ld.so]: invalid path '{}': {}", path, err)
            }

            DlError::NotFound
        })?;

        let file = {
            let flags = fcntl::O_RDONLY | fcntl::O_CLOEXEC;
            MmapFile::open(CStr::borrow(&path_c), flags).map_err(|err| {
                if debug {
                    eprintln!("[ld.so]: failed to open '{}': {}", path, err)
                }

                DlError::NotFound
            })?
        };

        Ok(file)
    }

    pub fn run_init(obj: &DSO) {
        use crate::platform::{self, types::c_char};

        if let Some((symbol, SymbolBinding::Global)) = obj.get_sym("__relibc_init_environ") {
            unsafe {
                symbol
                    .as_ptr()
                    .cast::<*mut *mut c_char>()
                    .write(platform::environ);
            }
        }

        obj.run_init();
    }

    fn promote_bind_now(&self, root: &Arc<DSO>) -> Result<()> {
        let global_scope = GLOBAL_SCOPE.read();

        let promote_one = |dep: &Arc<DSO>| -> Result<()> {
            dep.lazy_relocate(&global_scope, Resolve::Now)
                .map_err(|_| DlError::Malformed)
        };

        match root.scope() {
            Scope::Global { objs } => {
                for weak in objs {
                    if let Some(dep) = weak.upgrade() {
                        promote_one(&dep)?;
                    }
                }
            }
            Scope::Local { objs, .. } => {
                for dep in objs {
                    promote_one(dep)?;
                }
            }
        }

        Ok(())
    }

    fn scope_debug(&self) {
        if self.config.debug_flags.contains(DebugFlags::SCOPES) {
            eprintln!("[ld.so]: =========== SCOPES ==========");
            GLOBAL_SCOPE.read().debug();
            for obj in self.objects.values() {
                obj.scope().debug();
            }
            eprintln!("[ld.so]: ==============================");
        }
    }
}

// GOT[1] = object_id
// GOT[2] = __plt_resolve_trampoline
//
// The stubs in .plt will push the relocation index and the object pointer onto
// the stack and jump to [`__plt_resolve_trampoline`]. The trampoline will then
// call this function to resolve the symbol and update the respective GOT entry.
// The trampoline will then jump to the resolved symbol.
//
// FIXME(andypython): 32-bit
#[cfg(target_pointer_width = "64")]
extern "C" fn __plt_resolve_inner(obj: *const DSO, relocation_index: c_uint) -> *mut c_void {
    let obj = unsafe { &*obj };
    let obj_base = obj.base as usize;
    let jmprel = obj.dynamic.jmprel;

    let rela = unsafe { &*(jmprel as *const Rela).add(relocation_index as usize) };
    assert_eq!(rela.r_type(NativeEndian, false), elf::R_X86_64_JUMP_SLOT);

    let sym = obj
        .dynamic
        .symbol(rela.symbol(NativeEndian, false).unwrap())
        .expect("symbol not found");
    assert_ne!(sym.st_name(NativeEndian), 0);

    let name = core::str::from_utf8(
        obj.dynamic
            .dynstrtab
            .get(sym.st_name(NativeEndian))
            .unwrap(),
    )
    .expect("non utf8 symbol name");

    let resolved = resolve_sym(name, &[&GLOBAL_SCOPE.read(), obj.scope()])
        .map(|(sym, _, _)| sym)
        .unwrap_or_else(|| panic!("symbol '{name}' not found"))
        .as_ptr();

    let ptr = if obj.pie {
        (obj_base as u64 + rela.r_offset(NativeEndian)) as *mut u64
    } else {
        rela.r_offset(NativeEndian) as *mut u64
    };
    #[cfg(feature = "trace_tls")]
    log::trace!("@plt: {} -> *mut {:p}", name, ptr);

    unsafe { *ptr = resolved as u64 }
    resolved
}

unsafe extern "C" {
    pub(super) fn __plt_resolve_trampoline() -> usize;
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    "
.global __plt_resolve_trampoline
.hidden __plt_resolve_trampoline
__plt_resolve_trampoline:
    push    rsi
    push    rdi
 
    mov     rdi, qword ptr [rsp + 0x10]
    mov     rsi, qword ptr [rsp + 0x18]

    // stash the floating point argument registers
    sub     rsp, 128
    movdqu  [rsp + 0x00], xmm0
    movdqu  [rsp + 0x10], xmm1
    movdqu  [rsp + 0x20], xmm2
    movdqu  [rsp + 0x30], xmm3
    movdqu  [rsp + 0x40], xmm4
    movdqu  [rsp + 0x50], xmm5
    movdqu  [rsp + 0x60], xmm6
    movdqu  [rsp + 0x70], xmm7

    push   rax
    push   rcx
    push   rdx
    push   r8
    push   r9
    push   r10

    push   rbp
    mov    rbp, rsp
    and    rsp, 0xfffffffffffffff0
    call   {__plt_resolve_inner}
    mov    r11, rax
    mov    rsp, rbp
    pop    rbp

    pop    r10
    pop    r9
    pop    r8
    pop    rdx
    pop    rcx
    pop    rax

    movdqu  xmm7, [rsp + 0x70]
    movdqu  xmm6, [rsp + 0x60]
    movdqu  xmm5, [rsp + 0x50]
    movdqu  xmm4, [rsp + 0x40]
    movdqu  xmm3, [rsp + 0x30]
    movdqu  xmm2, [rsp + 0x20]
    movdqu  xmm1, [rsp + 0x10]
    movdqu  xmm0, [rsp + 0x00]
    add     rsp, 128

    pop    rdi
    pop    rsi

    add    rsp, 0x10
    jmp    r11

    ud2
.size __plt_resolve_trampoline, . - __plt_resolve_trampoline
",
    __plt_resolve_inner = sym __plt_resolve_inner
);

#[cfg(target_arch = "x86")]
core::arch::global_asm!(
    "
.global __plt_resolve_trampoline
.hidden __plt_resolve_trampoline
__plt_resolve_trampoline:
    ud2
.size __plt_resolve_trampoline, . - __plt_resolve_trampoline
    "
);

#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    "
.global __plt_resolve_trampoline
.hidden __plt_resolve_trampoline
__plt_resolve_trampoline:
    udf #0
.size __plt_resolve_trampoline, . - __plt_resolve_trampoline
    "
);

#[cfg(target_arch = "riscv64")]
core::arch::global_asm!(
    "
.global __plt_resolve_trampoline
.hidden __plt_resolve_trampoline
__plt_resolve_trampoline:
    unimp
.size __plt_resolve_trampoline, . - __plt_resolve_trampoline
    "
);
