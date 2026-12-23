use core::ffi::{c_char, c_int, c_uint};

pub use drm_sys::{
    __kernel_size_t, DRM_PROP_NAME_LEN, drm_clip_rect, drm_gem_close, drm_get_cap,
    drm_mode_card_res, drm_mode_closefb, drm_mode_connector_set_property, drm_mode_create_dumb,
    drm_mode_crtc, drm_mode_crtc_lut, drm_mode_crtc_page_flip_target, drm_mode_cursor,
    drm_mode_cursor2, drm_mode_destroy_dumb, drm_mode_fb_cmd, drm_mode_fb_cmd2,
    drm_mode_fb_dirty_cmd, drm_mode_get_blob, drm_mode_get_connector, drm_mode_get_encoder,
    drm_mode_get_plane, drm_mode_get_plane_res, drm_mode_get_property, drm_mode_map_dumb,
    drm_mode_modeinfo, drm_mode_obj_get_properties, drm_mode_property_enum, drm_mode_set_plane,
    drm_prime_handle, drm_set_client_cap, drm_set_client_name, drm_set_version, drm_unique,
    drm_version,
};

pub const VERSION: u64 = 0;
define_ioctl_data! {
    struct drm_version, DrmVersion {
        version_major: c_int,
        version_minor: c_int,
        version_patchlevel: c_int,
        name_len: __kernel_size_t,
        name: *mut c_char [array<c_char, name_len>],
        date_len: __kernel_size_t,
        date: *mut c_char [array<c_char, date_len>],
        desc_len: __kernel_size_t,
        desc: *mut c_char [array<c_char, desc_len>],
    }
}

pub const GET_UNIQUE: u64 = 0x01;
define_ioctl_data! {
    struct drm_unique, DrmUnique {
        unique_len: __kernel_size_t,
        unique: *mut c_char [array<c_char, unique_len>],
    }
}

pub const SET_VERSION: u64 = 0x07;
define_ioctl_data! {
    struct drm_set_version, DrmSetVersion {
        drm_di_major: c_int,
        drm_di_minor: c_int,
        drm_dd_major: c_int,
        drm_dd_minor: c_int,
    }
}

pub const GEM_CLOSE: u64 = 0x09;
define_ioctl_data! {
    struct drm_gem_close, DrmGemClose {
        handle: u32,
        pad: u32,
    }
}

pub const GET_CAP: u64 = 0x0C;
pub use drm_sys::DRM_CAP_DUMB_BUFFER;
define_ioctl_data! {
    struct drm_get_cap, DrmGetCap {
        capability: u64,
        value: u64,
    }
}

pub const SET_CLIENT_CAP: u64 = 0x0D;
pub use drm_sys::DRM_CLIENT_CAP_CURSOR_PLANE_HOTSPOT;
define_ioctl_data! {
    struct drm_set_client_cap, DrmSetClientCap {
        capability: u64,
        value: u64,
    }
}

pub const PRIME_HANDLE_TO_FD: u64 = 0x2D;
pub const PRIME_FD_TO_HANDLE: u64 = 0x2E;
define_ioctl_data! {
    struct drm_prime_handle, DrmPrimeHandle {
        handle: u32,
        flags: u32,
        fd: i32,
    }
}

pub const MODE_GETRESOURCES: u64 = 0xA0;
define_ioctl_data! {
    struct drm_mode_card_res, DrmModeCardRes {
        fb_id_ptr: u64 [array<u32, count_fbs>],
        crtc_id_ptr: u64 [array<u32, count_crtcs>],
        connector_id_ptr: u64 [array<u32, count_connectors>],
        encoder_id_ptr: u64 [array<u32, count_encoders>],
        count_fbs: u32,
        count_crtcs: u32,
        count_connectors: u32,
        count_encoders: u32,
        min_width: u32,
        max_width: u32,
        min_height: u32,
        max_height: u32,
    }
}

pub const MODE_GET_CRTC: u64 = 0xA1;
pub const MODE_SET_CRTC: u64 = 0xA2;
define_ioctl_data! {
    struct drm_mode_crtc, DrmModeCrtc {
        set_connectors_ptr: u64 [array<u32, count_connectors>],
        count_connectors: u32,
        crtc_id: u32,
        fb_id: u32,
        x: u32,
        y: u32,
        gamma_size: u32,
        mode_valid: u32,
        mode: drm_mode_modeinfo,
    }
}

pub const MODE_CURSOR: u64 = 0xA3;
define_ioctl_data! {
    struct drm_mode_cursor, DrmModeCursor {
        flags: u32,
        crtc_id: u32,
        x: i32,
        y:i32,
        width:u32,
        height:u32,
        handle:u32,
    }
}

pub const MODE_GETGAMMA: u64 = 0xA4;
pub const MODE_SETGAMMA: u64 = 0xA5;
define_ioctl_data! {
    struct drm_mode_crtc_lut, DrmModeCrtcLut {
        crtc_id: u32,
        gamma_size: u32,
        red: u64 [array<u16, gamma_size>],
        green: u64 [array<u16, gamma_size>],
        blue: u64 [array<u16, gamma_size>],
    }
}

pub const MODE_GETENCODER: u64 = 0xA6;
define_ioctl_data! {
    struct drm_mode_get_encoder, DrmModeGetEncoder {
        encoder_id: u32,
        encoder_type: u32,
        crtc_id: u32,
        possible_crtcs: u32,
        possible_clones: u32,
    }
}

pub const MODE_GETCONNECTOR: u64 = 0xA7;
define_ioctl_data! {
    struct drm_mode_get_connector, DrmModeGetConnector {
        encoders_ptr: u64 [array<u32, count_encoders>],
        modes_ptr: u64 [array<drm_mode_modeinfo, count_modes>],
        props_ptr: u64 [array<u32, count_props>],
        prop_values_ptr: u64 [array<u64, count_props>],
        count_modes: u32,
        count_props: u32,
        count_encoders: u32,
        encoder_id: u32,
        connector_id: u32,
        connector_type: u32,
        connector_type_id: u32,
        connection: u32,
        mm_width: u32,
        mm_height: u32,
        subpixel: u32,
        pad: u32,
    }
}

pub const MODE_GETPROPERTY: u64 = 0xAA;
define_ioctl_data! {
    struct drm_mode_get_property, DrmModeGetProperty {
        values_ptr: u64 [array<u64, count_values>],
        enum_blob_ptr: u64 [array<drm_mode_property_enum, count_enum_blobs>],
        prop_id: u32,
        flags: u32,
        name: [c_char; DRM_PROP_NAME_LEN as usize],
        count_values: u32,
        count_enum_blobs: u32,
    }
}

pub const MODE_SETPROPERTY: u64 = 0xAB;
define_ioctl_data! {
    struct drm_mode_connector_set_property, DrmModeConnectorSetProperty {
        value: u64,
        prop_id: u32,
        connector_id: u32,
    }
}

pub const MODE_GETPROPBLOB: u64 = 0xAC;
define_ioctl_data! {
    struct drm_mode_get_blob, DrmModeGetBlob {
        blob_id: u32,
        length: u32,
        data: u64 [array<u8, length>],
    }
}

pub const MODE_GETFB: u64 = 0xAD;
pub const MODE_ADDFB: u64 = 0xAE;
define_ioctl_data! {
    struct drm_mode_fb_cmd, DrmModeFbCmd {
        fb_id: u32,
        width: u32,
        height: u32,
        pitch: u32,
        bpp: u32,
        depth: u32,
        handle: u32,
    }
}

pub const MODE_RMFB: u64 = 0xAF;
define_ioctl_data! {
    struct standin_for_uint, StandinForUint {
        inner: c_uint,
    }
}

#[repr(transparent)]
#[allow(non_camel_case_types)]
pub struct standin_for_uint {
    pub inner: c_uint,
}

pub const MODE_PAGE_FLIP: u64 = 0xB0;
define_ioctl_data! {
    struct drm_mode_crtc_page_flip_target, DrmModeCrtcPageFlipTarget {
        crtc_id: u32,
        fb_id: u32,
        flags: u32,
        sequence: u32,
        user_data: u64,
    }
}

pub const MODE_DIRTYFB: u64 = 0xB1;
define_ioctl_data! {
    struct drm_mode_fb_dirty_cmd, DrmModeFbDirtyCmd {
        fb_id: u32,
        flags: u32,
        color: u32,
        num_clips: u32,
        clips_ptr: u64 [array<drm_clip_rect, num_clips>],
    }
}

pub const MODE_CREATE_DUMB: u64 = 0xB2;
define_ioctl_data! {
    struct drm_mode_create_dumb, DrmModeCreateDumb {
        height: u32,
        width: u32,
        bpp: u32,
        flags: u32,
        handle: u32,
        pitch: u32,
        size: u64,
    }
}

pub const MODE_MAP_DUMB: u64 = 0xB3;
define_ioctl_data! {
    struct drm_mode_map_dumb, DrmModeMapDumb {
        handle: u32,
        pad: u32,
        offset: u64,
    }
}

pub const MODE_DESTROY_DUMB: u64 = 0xB4;
define_ioctl_data! {
    struct drm_mode_destroy_dumb, DrmModeDestroyDumb {
        handle: u32,
    }
}

pub const MODE_GETPLANERESOURCES: u64 = 0xB5;
define_ioctl_data! {
    struct drm_mode_get_plane_res, DrmModeGetPlaneRes {
        plane_id_ptr: u64 [array<u32, count_planes>],
        count_planes: u32,
    }
}

pub const MODE_GETPLANE: u64 = 0xB6;
define_ioctl_data! {
    struct drm_mode_get_plane, DrmModeGetPlane {
        plane_id: u32,
        crtc_id: u32,
        fb_id: u32,
        possible_crtcs: u32,
        gamma_size: u32,
        count_format_types: u32,
        format_type_ptr: u64 [array<u32, count_format_types>],
    }
}

pub const MODE_SETPLANE: u64 = 0xB7;
define_ioctl_data! {
    struct drm_mode_set_plane, DrmModeSetPlane {
        plane_id: u32,
        crtc_id: u32,
        fb_id: u32,
        flags: u32,
        crtc_x: i32,
        crtc_y: i32,
        crtc_w: u32,
        crtc_h: u32,
        src_x: u32,
        src_y: u32,
        src_h: u32,
        src_w: u32,
    }
}

pub const MODE_ADDFB2: u64 = 0xB8;
define_ioctl_data! {
    struct drm_mode_fb_cmd2, DrmModeFbCmd2 {
        fb_id: u32,
        width: u32,
        height: u32,
        pixel_format: u32,
        flags: u32,
        handles: [u32; 4],
        pitches: [u32; 4],
        offsets: [u32; 4],
        modifier: [u64; 4],
    }
}

pub const MODE_OBJ_GETPROPERTIES: u64 = 0xB9;
define_ioctl_data! {
    struct drm_mode_obj_get_properties, DrmModeObjGetProperties {
        props_ptr: u64 [array<u32, count_props>],
        prop_values_ptr: u64 [array<u64, count_props>],
        count_props: u32,
        obj_id: u32,
        obj_type: u32,
    }
}

pub const MODE_CURSOR2: u64 = 0xBB;
define_ioctl_data! {
    struct drm_mode_cursor2, DrmModeCursor2 {
        flags: u32,
        crtc_id: u32,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        handle: u32,
        hot_x: i32,
        hot_y: i32,
    }
}

pub const MODE_GETFB2: u64 = 0xCE;

pub const MODE_CLOSE_FB: u64 = 0xD0;
define_ioctl_data! {
    struct drm_mode_closefb, DrmModeClosefb {
        fb_id: u32,
        pad: u32,
    }
}

pub const SET_CLIENT_NAME: u64 = 0xD1;
pub use drm_sys::DRM_CLIENT_NAME_MAX_LEN;
define_ioctl_data! {
    struct drm_set_client_name, DrmSetClientName {
        name_len: u64,
        name: u64 [array<u8, name_len>],
    }
}
