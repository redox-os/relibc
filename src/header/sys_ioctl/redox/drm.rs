use core::slice;

use redox_ioctl::{IoctlData, drm::*};
use redox_protocols::protocol::F_SETFD;
use syscall::flag::O_RDWR;

use crate::{
    error::{Errno, Result},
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
}

pub(super) unsafe fn ioctl(fd: c_int, func: u8, buf: IoctlBuffer) -> Result<c_int> {
    let dev = Dev::new(fd)?;
    match u64::from(func) {
        VERSION => unsafe { dev.ioctl_rw::<drm_version>(buf, VERSION) },
        GET_UNIQUE => unsafe { dev.ioctl_rw::<drm_unique>(buf, GET_UNIQUE) },
        SET_VERSION => unsafe { dev.ioctl_rw::<drm_set_version>(buf, SET_VERSION) },
        GET_CAP => unsafe { dev.ioctl_rw::<drm_get_cap>(buf, GET_CAP) },
        SET_CLIENT_CAP => unsafe { dev.ioctl_write::<drm_set_client_cap>(buf, SET_CLIENT_CAP) },
        PRIME_HANDLE_TO_FD => unsafe { dev.prime_handle_to_fd(buf) },
        PRIME_FD_TO_HANDLE => unsafe { dev.prime_fd_to_handle(buf) },
        MODE_CARD_RES => unsafe { dev.ioctl_rw::<drm_mode_card_res>(buf, MODE_CARD_RES) },
        MODE_GET_CRTC => unsafe { dev.ioctl_rw::<drm_mode_crtc>(buf, MODE_GET_CRTC) },
        MODE_SET_CRTC => unsafe { dev.ioctl_rw::<drm_mode_crtc>(buf, MODE_SET_CRTC) },
        MODE_CURSOR => unsafe { dev.ioctl_write::<drm_mode_cursor>(buf, MODE_CURSOR) },
        MODE_GETGAMMA => unsafe { dev.ioctl_write::<drm_mode_crtc_lut>(buf, MODE_GETGAMMA) },
        MODE_SETGAMMA => unsafe { dev.ioctl_write::<drm_mode_crtc_lut>(buf, MODE_SETGAMMA) },
        MODE_GET_ENCODER => unsafe { dev.ioctl_rw::<drm_mode_get_encoder>(buf, MODE_GET_ENCODER) },
        MODE_GET_CONNECTOR => unsafe {
            dev.ioctl_rw::<drm_mode_get_connector>(buf, MODE_GET_CONNECTOR)
        },
        MODE_GET_PROPERTY => unsafe {
            dev.ioctl_rw::<drm_mode_get_property>(buf, MODE_GET_PROPERTY)
        },
        MODE_SET_PROPERTY => unsafe {
            dev.ioctl_rw::<drm_mode_connector_set_property>(buf, MODE_SET_PROPERTY)
        },
        MODE_GET_PROP_BLOB => unsafe { dev.ioctl_rw::<drm_mode_get_blob>(buf, MODE_GET_PROP_BLOB) },
        MODE_GET_FB => unsafe { dev.ioctl_rw::<drm_mode_fb_cmd>(buf, MODE_GET_FB) },
        MODE_ADD_FB => unsafe { dev.ioctl_rw::<drm_mode_fb_cmd>(buf, MODE_ADD_FB) },
        MODE_RM_FB => unsafe { dev.ioctl_rw::<standin_for_uint>(buf, MODE_RM_FB) },
        MODE_PAGE_FLIP => unsafe {
            dev.ioctl_rw::<drm_mode_crtc_page_flip_target>(buf, MODE_PAGE_FLIP)
        },
        MODE_DIRTYFB => unsafe { dev.ioctl_rw::<drm_mode_fb_dirty_cmd>(buf, MODE_DIRTYFB) },
        MODE_CREATE_DUMB => unsafe { dev.ioctl_rw::<drm_mode_create_dumb>(buf, MODE_CREATE_DUMB) },
        MODE_MAP_DUMB => unsafe { dev.ioctl_rw::<drm_mode_map_dumb>(buf, MODE_MAP_DUMB) },
        MODE_DESTROY_DUMB => unsafe {
            dev.ioctl_rw::<drm_mode_destroy_dumb>(buf, MODE_DESTROY_DUMB)
        },
        MODE_GET_PLANE_RES => unsafe {
            dev.ioctl_rw::<drm_mode_get_plane_res>(buf, MODE_GET_PLANE_RES)
        },
        MODE_GET_PLANE => unsafe { dev.ioctl_rw::<drm_mode_get_plane>(buf, MODE_GET_PLANE) },
        MODE_SET_PLANE => unsafe { dev.ioctl_rw::<drm_mode_set_plane>(buf, MODE_SET_PLANE) },
        MODE_ADD_FB2 => unsafe { dev.ioctl_rw::<drm_mode_fb_cmd2>(buf, MODE_ADD_FB2) },
        MODE_OBJ_GET_PROPERTIES => unsafe {
            dev.ioctl_rw::<drm_mode_obj_get_properties>(buf, MODE_OBJ_GET_PROPERTIES)
        },
        MODE_CURSOR2 => unsafe { dev.ioctl_write::<drm_mode_cursor2>(buf, MODE_CURSOR2) },
        MODE_GET_FB2 => unsafe { dev.ioctl_rw::<drm_mode_fb_cmd2>(buf, MODE_GET_FB2) },
        MODE_CLOSE_FB => unsafe { dev.ioctl_rw::<drm_mode_closefb>(buf, MODE_CLOSE_FB) },
        SET_CLIENT_NAME => unsafe { dev.ioctl_write::<drm_set_client_name>(buf, SET_CLIENT_NAME) },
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
