use core::{
    ffi::{c_ulong, c_void},
    slice,
};

use redox_ioctl::{IoctlData, drm::*, drm_virtgpu::*};
use redox_protocols::protocol::F_SETFD;
use syscall::flag::O_RDWR;

use crate::{
    error::{Errno, Result, ResultExt},
    header::{errno::EINVAL, fcntl::sys::FD_CLOEXEC},
    platform::types::c_int,
};

use super::IoctlBuffer;

const DRM_FORMAT_ARGB8888: u32 = 0x34325241; // 'AR24' fourcc code, for ARGB8888

fn id_index(id: u32) -> u32 {
    id & 0xFF
}

fn conn_id(i: u32) -> u32 {
    id_index(i) | (1 << 8)
}

fn crtc_id(i: u32) -> u32 {
    id_index(i) | (1 << 9)
}

fn enc_id(i: u32) -> u32 {
    id_index(i) | (1 << 10)
}

fn fb_id(i: u32) -> u32 {
    id_index(i) | (1 << 11)
}

fn fb_handle_id(i: u32) -> u32 {
    id_index(i) | (1 << 12)
}

fn plane_id(i: u32) -> u32 {
    id_index(i) | (1 << 13)
}

unsafe fn copy_array<T: Copy>(src: &[T], dst_ptr: *mut T, dst_len: usize) -> usize {
    let dst = unsafe { slice::from_raw_parts_mut(dst_ptr, dst_len) };
    dst.copy_from_slice(&src[..src.len().min(dst_len)]);
    src.len()
}

struct Dev {
    fd: c_int,
}

impl Dev {
    fn new(fd: c_int) -> Result<Self> {
        //TODO: check display scheme using fpath?
        Ok(Self { fd })
    }

    unsafe fn ioctl_rw<T: IoctlData>(&self, mut buf: IoctlBuffer, func: u64) -> Result<c_int> {
        let mut data = unsafe { buf.read::<T>() }?;
        let mut wire = unsafe { data.write() };
        let res = redox_rt::sys::sys_call_rw(
            self.fd as usize,
            &mut wire,
            syscall::CallFlags::empty(),
            &[func],
        )?;
        unsafe { data.read_from(&wire) };
        (unsafe { buf.write(data) })?;
        Ok(res as c_int)
    }

    unsafe fn ioctl_read<T: IoctlData>(&self, mut buf: IoctlBuffer, func: u64) -> Result<c_int> {
        let mut data = unsafe { buf.read::<T>() }?;
        let mut wire = unsafe { data.write() };
        let res = redox_rt::sys::sys_call_ro(
            self.fd as usize,
            &mut wire,
            syscall::CallFlags::empty(),
            &[func],
        )?;
        unsafe { data.read_from(&wire) };
        (unsafe { buf.write(data) })?;
        Ok(res as c_int)
    }

    unsafe fn ioctl_write<T: IoctlData>(&self, buf: IoctlBuffer, func: u64) -> Result<c_int> {
        let data = unsafe { buf.read::<T>() }?;
        let wire = unsafe { data.write() };
        let res = redox_rt::sys::sys_call_wo(
            self.fd as usize,
            &wire,
            syscall::CallFlags::empty(),
            &[func],
        )?;
        Ok(res as c_int)
    }

    unsafe fn ioctl_none(&self, buf: IoctlBuffer, func: u64) -> Result<c_int> {
        buf.assert_none()?;
        let res = redox_rt::sys::sys_call_wo(
            self.fd as usize,
            &[],
            syscall::CallFlags::empty(),
            &[func],
        )?;
        Ok(res as c_int)
    }

    unsafe fn prime_handle_to_fd(&self, mut buf: IoctlBuffer) -> Result<c_int> {
        let mut data = unsafe { buf.read::<drm_prime_handle>() }?;
        let writable = (data.flags & O_RDWR as u32) != 0;
        let mut metadata = [0u8; 16];
        metadata[0..8].copy_from_slice(&PRIME_HANDLE_TO_FD.to_ne_bytes());
        metadata[8..12].copy_from_slice(&data.handle.to_ne_bytes());
        metadata[12..16].copy_from_slice(&(if writable { 1u32 } else { 0u32 }).to_ne_bytes());
        let new_fd = redox_rt::sys::dup(self.fd as usize, &metadata)?;
        if (data.flags & FD_CLOEXEC as u32) != 0 {
            redox_rt::sys::fcntl(new_fd as usize, F_SETFD, FD_CLOEXEC as usize)?;
        }
        data.fd = new_fd as i32;
        unsafe { buf.write(data) }?;
        Ok(0)
    }

    unsafe fn prime_fd_to_handle(&self, mut buf: IoctlBuffer) -> Result<c_int> {
        let mut data = unsafe { buf.read::<drm_prime_handle>() }?;
        let metadata = [PRIME_FD_TO_HANDLE];
        let handle = redox_rt::sys::sys_call_wo(
            &[self.fd as usize, data.fd as usize][..],
            &[],
            syscall::CallFlags::empty(),
            &metadata,
        )?;
        data.handle = handle as u32;
        unsafe { buf.write(data) }?;
        Ok(0)
    }

    unsafe fn virtgpu_getparam(&self, buf: &IoctlBuffer) -> core::prelude::v1::Result<i32, Errno> {
        let data = unsafe { buf.read::<drm_virtgpu_getparam>() }?;
        let mut wire = drm_virtgpu_getparam {
            param: data.param,
            value: 0,
        };
        let res = redox_rt::sys::sys_call_rw(
            self.fd as usize,
            unsafe {
                &mut *core::ptr::from_mut(&mut wire)
                    .cast::<[u8; size_of::<drm_virtgpu_getparam>()]>()
            },
            syscall::CallFlags::empty(),
            &[(REDOX_DRM_DRIVER_VIRTGPU << 8) | u64::from(DRM_VIRTGPU_GETPARAM)],
        )?;
        unsafe { *(data.value as *mut c_int) = wire.value as c_int };
        Ok(res as c_int)
    }
}

pub(super) unsafe fn ioctl(fd: c_int, func: u8, buf: IoctlBuffer) -> Result<c_int> {
    let dev = Dev::new(fd)?;
    let func = u64::from(func);
    unsafe {
        match func {
            VERSION => dev.ioctl_rw::<drm_version>(buf, func),
            GET_UNIQUE => dev.ioctl_rw::<drm_unique>(buf, func),
            GET_MAGIC => dev.ioctl_read::<drm_auth>(buf, func),
            SET_VERSION => dev.ioctl_rw::<drm_set_version>(buf, func),
            GEM_CLOSE => dev.ioctl_write::<drm_gem_close>(buf, func),
            GET_CAP => dev.ioctl_rw::<drm_get_cap>(buf, func),
            SET_CLIENT_CAP => dev.ioctl_write::<drm_set_client_cap>(buf, func),
            AUTH_MAGIC => dev.ioctl_write::<drm_auth>(buf, func),
            SET_MASTER => dev.ioctl_none(buf, func),
            DROP_MASTER => dev.ioctl_none(buf, func),
            PRIME_HANDLE_TO_FD => dev.prime_handle_to_fd(buf),
            PRIME_FD_TO_HANDLE => dev.prime_fd_to_handle(buf),
            CRTC_GET_SEQUENCE => dev.ioctl_rw::<drm_crtc_get_sequence>(buf, func),
            CRTC_QUEUE_SEQUENCE => dev.ioctl_rw::<drm_crtc_queue_sequence>(buf, func),
            MODE_GETRESOURCES => dev.ioctl_rw::<drm_mode_card_res>(buf, func),
            MODE_GET_CRTC => dev.ioctl_rw::<drm_mode_crtc>(buf, func),
            MODE_SET_CRTC => dev.ioctl_rw::<drm_mode_crtc>(buf, func),
            MODE_CURSOR => dev.ioctl_rw::<drm_mode_cursor>(buf, func),
            MODE_GETGAMMA => dev.ioctl_rw::<drm_mode_crtc_lut>(buf, func),
            MODE_SETGAMMA => dev.ioctl_rw::<drm_mode_crtc_lut>(buf, func),
            MODE_GETENCODER => dev.ioctl_rw::<drm_mode_get_encoder>(buf, func),
            MODE_GETCONNECTOR => dev.ioctl_rw::<drm_mode_get_connector>(buf, func),
            MODE_GETPROPERTY => dev.ioctl_rw::<drm_mode_get_property>(buf, func),
            MODE_SETPROPERTY => dev.ioctl_rw::<drm_mode_connector_set_property>(buf, func),
            MODE_GETPROPBLOB => dev.ioctl_rw::<drm_mode_get_blob>(buf, func),
            MODE_GETFB => dev.ioctl_rw::<drm_mode_fb_cmd>(buf, func),
            MODE_ADDFB => dev.ioctl_rw::<drm_mode_fb_cmd>(buf, func),
            MODE_RMFB => dev.ioctl_rw::<standin_for_uint>(buf, func),
            MODE_PAGE_FLIP => dev.ioctl_rw::<drm_mode_crtc_page_flip_target>(buf, func),
            MODE_DIRTYFB => dev.ioctl_rw::<drm_mode_fb_dirty_cmd>(buf, func),
            MODE_CREATE_DUMB => dev.ioctl_rw::<drm_mode_create_dumb>(buf, func),
            MODE_MAP_DUMB => dev.ioctl_rw::<drm_mode_map_dumb>(buf, func),
            MODE_DESTROY_DUMB => dev.ioctl_rw::<drm_mode_destroy_dumb>(buf, func),
            MODE_GETPLANERESOURCES => dev.ioctl_rw::<drm_mode_get_plane_res>(buf, func),
            MODE_GETPLANE => dev.ioctl_rw::<drm_mode_get_plane>(buf, func),
            MODE_SETPLANE => dev.ioctl_rw::<drm_mode_set_plane>(buf, func),
            MODE_ADDFB2 => dev.ioctl_rw::<drm_mode_fb_cmd2>(buf, func),
            MODE_OBJ_GETPROPERTIES => dev.ioctl_rw::<drm_mode_obj_get_properties>(buf, func),
            MODE_OBJ_SETPROPERTY => dev.ioctl_rw::<drm_mode_obj_set_property>(buf, func),
            MODE_CURSOR2 => dev.ioctl_rw::<drm_mode_cursor2>(buf, MODE_CURSOR2),
            MODE_CREATEPROPBLOB => dev.ioctl_rw::<drm_mode_create_blob>(buf, func),
            MODE_DESTROYPROPBLOB => dev.ioctl_rw::<drm_mode_destroy_blob>(buf, func),
            SYNCOBJ_CREATE => dev.ioctl_rw::<drm_syncobj_create>(buf, func),
            SYNCOBJ_DESTROY => dev.ioctl_rw::<drm_syncobj_destroy>(buf, func),
            SYNCOBJ_WAIT => dev.ioctl_rw::<drm_syncobj_wait>(buf, func),
            SYNCOBJ_RESET => dev.ioctl_rw::<drm_syncobj_array>(buf, func),
            SYNCOBJ_SIGNAL => dev.ioctl_rw::<drm_syncobj_array>(buf, func),
            MODE_LIST_LESSEES => dev.ioctl_rw::<drm_mode_list_lessees>(buf, func),
            MODE_GET_LEASE => dev.ioctl_rw::<drm_mode_get_lease>(buf, func),
            MODE_REVOKE_LEASE => dev.ioctl_rw::<drm_mode_revoke_lease>(buf, func),
            SYNCOBJ_TIMELINE_WAIT => dev.ioctl_rw::<drm_syncobj_timeline_wait>(buf, func),
            SYNCOBJ_QUERY => dev.ioctl_rw::<drm_syncobj_timeline_array>(buf, func),
            SYNCOBJ_TRANSFER => dev.ioctl_rw::<drm_syncobj_transfer>(buf, func),
            SYNCOBJ_TIMELINE_SIGNAL => dev.ioctl_rw::<drm_syncobj_timeline_array>(buf, func),
            MODE_GETFB2 => dev.ioctl_rw::<drm_mode_fb_cmd2>(buf, func),
            MODE_CLOSEFB => dev.ioctl_rw::<drm_mode_closefb>(buf, func),
            SET_CLIENT_NAME => dev.ioctl_rw::<drm_set_client_name>(buf, func),
            _ => {
                todo_skip!(
                    0,
                    "unimplemented DRM ioctl({}, 0x{:02x}, {:?})",
                    fd,
                    func,
                    buf
                );
                Err(Errno(EINVAL))
            }
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn redox_drm_driver_ioctl_v1(
    fd: c_int,
    driver: c_ulong,
    request: c_ulong,
    out: *mut c_void,
) -> c_int {
    // See https://docs.kernel.org/userspace-api/ioctl/ioctl-decoding.html for details
    let dir = (request >> 30) & 0b11;
    let size = ((request >> 16) & 0x3FFF) as usize;
    let name = (((request >> 8) & 0xFF) as u8) as char;
    let func = (request & 0xFF) as u8;
    match name {
        'd' => {
            let buf = match dir {
                0b10 => IoctlBuffer::Read(out, size),
                0b01 => IoctlBuffer::Write(out, size),
                0b11 => IoctlBuffer::ReadWrite(out, size),
                _ => IoctlBuffer::None,
            };
            unsafe { drm_driver_ioctl_inner(fd, driver, func, buf) }.or_minus_one_errno()
        }
        _ => Err(Errno(EINVAL)).or_minus_one_errno(),
    }
}

unsafe fn drm_driver_ioctl_inner(
    fd: c_int,
    driver: c_ulong,
    func: u8,
    buf: IoctlBuffer,
) -> Result<c_int> {
    let dev = Dev::new(fd)?;
    let driver = u64::from(driver);
    let func = u32::from(func.wrapping_sub(0x40 /* DRM_COMMAND_BASE */));
    let combined_func = (driver << 8) | u64::from(func);
    unsafe {
        match (driver, func) {
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_MAP) => {
                dev.ioctl_rw::<drm_virtgpu_map>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_EXECBUFFER) => {
                dev.ioctl_rw::<drm_virtgpu_execbuffer>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_GETPARAM) => dev.virtgpu_getparam(&buf),
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_RESOURCE_CREATE) => {
                dev.ioctl_rw::<drm_virtgpu_resource_create>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_RESOURCE_INFO) => {
                dev.ioctl_rw::<drm_virtgpu_resource_info>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_TRANSFER_FROM_HOST) => {
                dev.ioctl_rw::<drm_virtgpu_3d_transfer_from_host>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_TRANSFER_TO_HOST) => {
                dev.ioctl_rw::<drm_virtgpu_3d_transfer_to_host>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_WAIT) => {
                dev.ioctl_rw::<drm_virtgpu_3d_wait>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_GET_CAPS) => {
                dev.ioctl_rw::<drm_virtgpu_get_caps>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_RESOURCE_CREATE_BLOB) => {
                dev.ioctl_rw::<drm_virtgpu_resource_create_blob>(buf, combined_func)
            }
            (REDOX_DRM_DRIVER_VIRTGPU, DRM_VIRTGPU_CONTEXT_INIT) => {
                dev.ioctl_rw::<drm_virtgpu_context_init>(buf, combined_func)
            }
            _ => {
                todo_skip!(
                    0,
                    "unimplemented drm_driver_ioctl({}, {}, 0x{:02x}, {:?})",
                    fd,
                    driver,
                    func,
                    buf
                );
                Err(Errno(EINVAL))
            }
        }
    }
}
