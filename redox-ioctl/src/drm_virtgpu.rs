pub mod ffi {
    pub const DRM_VIRTGPU_MAP: u32 = 0x01;
    pub const DRM_VIRTGPU_EXECBUFFER: u32 = 0x02;
    pub const DRM_VIRTGPU_GETPARAM: u32 = 0x03;
    pub const DRM_VIRTGPU_RESOURCE_CREATE: u32 = 0x04;
    pub const DRM_VIRTGPU_RESOURCE_INFO: u32 = 0x05;
    pub const DRM_VIRTGPU_TRANSFER_FROM_HOST: u32 = 0x06;
    pub const DRM_VIRTGPU_TRANSFER_TO_HOST: u32 = 0x07;
    pub const DRM_VIRTGPU_WAIT: u32 = 0x08;
    pub const DRM_VIRTGPU_GET_CAPS: u32 = 0x09;
    pub const DRM_VIRTGPU_RESOURCE_CREATE_BLOB: u32 = 0x0a;
    pub const DRM_VIRTGPU_CONTEXT_INIT: u32 = 0x0b;

    pub const VIRTGPU_EXECBUF_FENCE_FD_IN: u32 = 0x01;
    pub const VIRTGPU_EXECBUF_FENCE_FD_OUT: u32 = 0x02;
    pub const VIRTGPU_EXECBUF_RING_IDX: u32 = 0x04;
    pub const VIRTGPU_EXECBUF_FLAGS: u32 =
        VIRTGPU_EXECBUF_FENCE_FD_IN | VIRTGPU_EXECBUF_FENCE_FD_OUT | VIRTGPU_EXECBUF_RING_IDX;

    #[repr(C)]
    pub struct drm_virtgpu_map {
        pub offset: u64,
        pub handle: u32,
        pub pad: u32,
    }

    pub const VIRTGPU_EXECBUF_SYNCOBJ_RESET: u32 = 0x01;
    pub const VIRTGPU_EXECBUF_SYNCOBJ_FLAGS: u32 = VIRTGPU_EXECBUF_SYNCOBJ_RESET;

    #[derive(Copy, Clone)]
    #[repr(C)]
    pub struct drm_virtgpu_execbuffer_syncobj {
        pub handle: u32,
        pub flags: u32,
        pub point: u64,
    }

    #[repr(C)]
    pub struct drm_virtgpu_execbuffer {
        pub flags: u32,
        pub size: u32,
        pub command: u64,
        pub bo_handles: u64,
        pub num_bo_handles: u32,
        pub fence_fd: i32,
        pub ring_idx: u32,
        pub syncobj_stride: u32,
        pub num_in_syncobjs: u32,
        pub num_out_syncobjs: u32,
        pub in_syncobjs: u64,
        pub out_syncobjs: u64,
    }

    pub const VIRTGPU_PARAM_3D_FEATURES: u32 = 1;
    pub const VIRTGPU_PARAM_CAPSET_QUERY_FIX: u32 = 2;
    pub const VIRTGPU_PARAM_RESOURCE_BLOB: u32 = 3;
    pub const VIRTGPU_PARAM_HOST_VISIBLE: u32 = 4;
    pub const VIRTGPU_PARAM_CROSS_DEVICE: u32 = 5;
    pub const VIRTGPU_PARAM_CONTEXT_INIT: u32 = 6;
    #[allow(non_upper_case_globals)]
    pub const VIRTGPU_PARAM_SUPPORTED_CAPSET_IDs: u32 = 7;
    pub const VIRTGPU_PARAM_EXPLICIT_DEBUG_NAME: u32 = 8;
    pub const VIRTGPU_PARAM_BLOB_ALIGNMENT: u32 = 9;

    #[repr(C)]
    pub struct drm_virtgpu_getparam {
        pub param: u64,
        pub value: u64,
    }

    #[repr(C)]
    pub struct drm_virtgpu_resource_create {
        pub target: u32,
        pub format: u32,
        pub bind: u32,
        pub width: u32,
        pub height: u32,
        pub depth: u32,
        pub array_size: u32,
        pub last_level: u32,
        pub nr_samples: u32,
        pub flags: u32,
        pub bo_handle: u32,
        pub res_handle: u32,
        pub size: u32,
        pub stride: u32,
    }

    #[repr(C)]
    pub struct drm_virtgpu_resource_info {
        pub bo_handle: u32,
        pub res_handle: u32,
        pub size: u32,
        pub blob_mem: u32,
    }

    #[derive(Copy, Clone)]
    #[repr(C)]
    pub struct drm_virtgpu_3d_box {
        pub x: u32,
        pub y: u32,
        pub z: u32,
        pub w: u32,
        pub h: u32,
        pub d: u32,
    }

    #[repr(C)]
    pub struct drm_virtgpu_3d_transfer_to_host {
        pub bo_handle: u32,
        pub box_: drm_virtgpu_3d_box,
        pub level: u32,
        pub offset: u32,
        pub stride: u32,
        pub layer_stride: u32,
    }

    #[repr(C)]
    pub struct drm_virtgpu_3d_transfer_from_host {
        pub bo_handle: u32,
        pub box_: drm_virtgpu_3d_box,
        pub level: u32,
        pub offset: u32,
        pub stride: u32,
        pub layer_stride: u32,
    }

    pub const VIRTGPU_WAIT_NOWAIT: u32 = 1;

    #[repr(C)]
    pub struct drm_virtgpu_3d_wait {
        pub handle: u32,
        pub flags: u32,
    }

    pub const VIRTGPU_DRM_CAPSET_VIRGL: u32 = 1;
    pub const VIRTGPU_DRM_CAPSET_VIRGL2: u32 = 2;
    pub const VIRTGPU_DRM_CAPSET_GFXSTREAM_VULKAN: u32 = 3;
    pub const VIRTGPU_DRM_CAPSET_VENUS: u32 = 4;
    pub const VIRTGPU_DRM_CAPSET_CROSS_DOMAIN: u32 = 5;
    pub const VIRTGPU_DRM_CAPSET_DRM: u32 = 6;

    #[repr(C)]
    pub struct drm_virtgpu_get_caps {
        pub cap_set_id: u32,
        pub cap_set_ver: u32,
        pub addr: u64,
        pub size: u32,
        pub pad: u32,
    }

    pub const VIRTGPU_BLOB_MEM_GUEST: u32 = 0x0001;
    pub const VIRTGPU_BLOB_MEM_HOST3D: u32 = 0x0002;
    pub const VIRTGPU_BLOB_MEM_HOST3D_GUEST: u32 = 0x0003;

    pub const VIRTGPU_BLOB_FLAG_USE_MAPPABLE: u32 = 0x0001;
    pub const VIRTGPU_BLOB_FLAG_USE_SHAREABLE: u32 = 0x0002;
    pub const VIRTGPU_BLOB_FLAG_USE_CROSS_DEVICE: u32 = 0x0004;

    pub const DRM_VIRTGPU_BLOB_FLAG_HINT_DEFER_MAPPING: u32 = 0x0001;

    #[repr(C)]
    pub struct drm_virtgpu_resource_create_blob {
        pub blob_mem: u32,
        pub blob_flags: u32,
        pub bo_handle: u32,
        pub res_handle: u32,
        pub size: u64,

        pub pad: u32,
        pub cmd_size: u32,
        pub cmd: u64,
        pub blob_id: u64,

        pub blob_hints: u32,
        pub pad2: u32,
    }

    pub const VIRTGPU_CONTEXT_PARAM_CAPSET_ID: u32 = 0x0001;
    pub const VIRTGPU_CONTEXT_PARAM_NUM_RINGS: u32 = 0x0002;
    pub const VIRTGPU_CONTEXT_PARAM_POLL_RINGS_MASK: u32 = 0x0003;
    pub const VIRTGPU_CONTEXT_PARAM_DEBUG_NAME: u32 = 0x0004;

    #[derive(Copy, Clone)]
    #[repr(C)]
    pub struct drm_virtgpu_context_set_param {
        pub param: u64,
        pub value: u64,
    }

    #[repr(C)]
    pub struct drm_virtgpu_context_init {
        pub num_params: u32,
        pub pad: u32,
        pub ctx_set_params: u64,
    }

    pub const VIRTGPU_EVENT_FENCE_SIGNALED: u32 = 0x90000000;
}
pub use ffi::*;

pub const REDOX_DRM_DRIVER_VIRTGPU: u64 = 2;

// DRM_VIRTGPU_MAP
define_ioctl_data! {
    struct drm_virtgpu_map, DrmVirtgpuMap {
        offset: u64,
        handle: u32,
        pad: u32,
    }
}

// DRM_VIRTGPU_EXECBUFFER
define_ioctl_data! {
    struct drm_virtgpu_execbuffer, DrmVirtgpuExecbuffer {
        flags: u32,
        size: u32,
        command: u64 [array<u8, size>],
        bo_handles: u64 [array<u32, num_bo_handles>],
        num_bo_handles: u32,
        fence_fd: i32, // FIXME handle in/out fds
        ring_idx: u32,
        syncobj_stride: u32, // FIXME use as stride for the *_syncobjs arrays below
        num_in_syncobjs: u32,
        num_out_syncobjs: u32,
        in_syncobjs: u64 [array<drm_virtgpu_execbuffer_syncobj, num_in_syncobjs>],
        out_syncobjs: u64 [array<drm_virtgpu_execbuffer_syncobj, num_out_syncobjs>],
    }
}

// DRM_VIRTGPU_GETPARAM
// FIXME support non-array pointers
// define_ioctl_data! {
//     struct drm_virtgpu_getparam, DrmVirtgpuGetparam {
//         param: u64,
//         value: u64 [ptr<c_int>],
//     }
// }

// DRM_VIRTGPU_RESOURCE_CREATE
define_ioctl_data! {
    struct drm_virtgpu_resource_create, DrmVirtgpuResourceCreate {
        target: u32,
        format: u32,
        bind: u32,
        width: u32,
        height: u32,
        depth: u32,
        array_size: u32,
        last_level: u32,
        nr_samples: u32,
        flags: u32,
        bo_handle: u32,
        res_handle: u32,
        size: u32,
        stride: u32,
    }
}

// DRM_VIRTGPU_RESOURCE_INFO
define_ioctl_data! {
    struct drm_virtgpu_resource_info, DrmVirtgpuResourceInfo {
        bo_handle: u32,
        res_handle: u32,
        size: u32,
        blob_mem: u32,
    }
}

// DRM_VIRTGPU_TRANSFER_FROM_HOST
define_ioctl_data! {
    struct drm_virtgpu_3d_transfer_from_host, DrmVirtgpu3dTransferFromHost {
        bo_handle: u32,
        box_: drm_virtgpu_3d_box,
        level: u32,
        offset: u32,
        stride: u32,
        layer_stride: u32,
    }
}

// DRM_VIRTGPU_TRANSFER_TO_HOST
define_ioctl_data! {
    struct drm_virtgpu_3d_transfer_to_host, DrmVirtgpu3dTransferToHost {
        bo_handle: u32,
        box_: drm_virtgpu_3d_box,
        level: u32,
        offset: u32,
        stride: u32,
        layer_stride: u32,
    }
}

// DRM_VIRTGPU_WAIT
define_ioctl_data! {
    struct drm_virtgpu_3d_wait, DrmVirtgpu3dWait {
        handle: u32,
        flags: u32,
    }
}

// DRM_VIRTGPU_GET_CAPS
define_ioctl_data! {
    struct drm_virtgpu_get_caps, DrmVirtgpuGetCaps {
        cap_set_id: u32,
        cap_set_ver: u32,
        addr: u64 [array<u8, size>],
        size: u32,
        pad: u32,
    }
}

// DRM_VIRTGPU_RESOURCE_CREATE_BLOB
define_ioctl_data! {
    struct drm_virtgpu_resource_create_blob, DrmVirtgpuResourceCreateBlob {
        blob_mem: u32,
        blob_flags: u32,
        bo_handle: u32,
        res_handle: u32,
        size: u64,

        pad: u32,
        cmd_size: u32,
        cmd: u64 [array<u8, cmd_size>],
        blob_id: u64,

        blob_hints: u32,
        pad2: u32,
    }
}

// DRM_VIRTGPU_CONTEXT_INIT
define_ioctl_data! {
    struct drm_virtgpu_context_init, DrmVirtgpuContextInit {
        num_params: u32,
        pad: u32,
        ctx_set_params: u64 [array<drm_virtgpu_context_set_param, num_params>],
    }
}
