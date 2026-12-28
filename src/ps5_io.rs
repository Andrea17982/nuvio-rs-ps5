//! Safe minimal wrappers over libSceVideoOut, libScePad, and libkernel_sys direct memory.
//! Only activates when running as a foreground app (e.g. PPSA title); gracefully degrades
//! to headless self-test mode when launched as a background payload on port 9021.

use core::ffi::{c_int, c_void};

pub const BTN_OPTIONS: u32 = 0x0000_0008;
pub const BTN_L2: u32 = 0x0000_0100;
pub const BTN_R2: u32 = 0x0000_0200;
pub const BTN_L1: u32 = 0x0000_0400;
pub const BTN_R1: u32 = 0x0000_0800;
pub const BTN_UP: u32 = 0x0000_0010;
pub const BTN_RIGHT: u32 = 0x0000_0020;
pub const BTN_DOWN: u32 = 0x0000_0040;
pub const BTN_LEFT: u32 = 0x0000_0080;
pub const BTN_TRIANGLE: u32 = 0x0000_1000;
pub const BTN_CIRCLE: u32 = 0x0000_2000;
pub const BTN_CROSS: u32 = 0x0000_4000;
pub const BTN_SQUARE: u32 = 0x0000_8000;
pub const BTN_TOUCHPAD: u32 = 0x0010_0000;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct VideoOutBufferAttribute {
    pub pixel_format: i32,
    pub tiling_mode: i32,
    pub aspect_ratio: i32,
    pub width: u32,
    pub height: u32,
    pub pitch_in_pixel: u32,
    pub option: u32,
    pub _reserved0: u32,
    pub _reserved1: u64,
}

#[repr(C, align(8))]
#[derive(Copy, Clone)]
pub struct PadData {
    pub buttons: u32,
    pub left_stick_x: u8,
    pub left_stick_y: u8,
    pub right_stick_x: u8,
    pub right_stick_y: u8,
    pub analog_l2: u8,
    pub analog_r2: u8,
    pub _pad: [u8; 246], // 256 bytes total: oversized safe padding for full PS5 ScePadData + PoorDS4 bridge
}

impl Default for PadData {
    fn default() -> Self {
        Self {
            buttons: 0,
            left_stick_x: 128,
            left_stick_y: 128,
            right_stick_x: 128,
            right_stick_y: 128,
            analog_l2: 0,
            analog_r2: 0,
            _pad: [0; 246],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct VideoOutBufferAttribute2 {
    pub _raw: [u8; 80],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct VideoOutBuffers {
    pub data: *mut c_void,
    pub metadata: *mut c_void,
    pub control: *mut c_void,
    pub reserved: *mut c_void,
}

extern "C" {
    pub fn sceVideoOutOpen(user_id: i32, bus_type: i32, index: i32, param: *const c_void) -> c_int;
    pub fn sceVideoOutClose(handle: c_int) -> c_int;
    pub fn sceVideoOutSetBufferAttribute(
        attr: *mut VideoOutBufferAttribute,
        pixel_format: u32,
        tiling_mode: u32,
        aspect_ratio: u32,
        width: u32,
        height: u32,
        pitch_in_pixel: u32,
    );
    pub fn sceVideoOutRegisterBuffers(
        handle: c_int,
        start_index: i32,
        addresses: *const *mut c_void,
        buffer_num: i32,
        attribute: *const VideoOutBufferAttribute,
    ) -> c_int;
    pub fn sceVideoOutSetBufferAttribute2(
        attr: *mut VideoOutBufferAttribute2,
        pixel_format: u64,
        tiling_mode: u32,
        width: u32,
        height: u32,
        option: u64,
        dcc_control: u32,
        dcc_clear_color: u64,
    );
    pub fn sceVideoOutRegisterBuffers2(
        handle: c_int,
        set_index: i32,
        buffer_index_start: i32,
        buffers: *const VideoOutBuffers,
        buffer_num: i32,
        attribute: *const VideoOutBufferAttribute2,
        category: i32,
        option: *mut c_void,
    ) -> c_int;
    pub fn sceVideoOutSubmitFlip(
        handle: c_int,
        buffer_index: i32,
        flip_mode: i32,
        flip_arg: i64,
    ) -> c_int;
    pub fn sceVideoOutIsFlipPending(handle: c_int) -> c_int;
    pub fn sceVideoOutSetFlipRate(handle: c_int, rate: i32) -> c_int;

    pub fn sceKernelAllocateDirectMemory(
        search_start: i64,
        search_end: i64,
        len: usize,
        alignment: usize,
        memory_type: i32,
        phys_addr_out: *mut i64,
    ) -> c_int;
    pub fn sceKernelMapDirectMemory(
        addr: *mut *mut c_void,
        len: usize,
        prot: i32,
        flags: i32,
        direct_memory_start: i64,
        alignment: usize,
    ) -> c_int;
    pub fn sceKernelReleaseDirectMemory(start: i64, len: usize) -> c_int;

    pub fn scePadOpen(user_id: i32, pad_type: i32, index: i32, param: *const c_void) -> c_int;
    pub fn scePadReadState(handle: c_int, data: *mut PadData) -> c_int;
    pub fn scePadClose(handle: c_int) -> c_int;
    pub fn sceSystemServiceHideSplashScreen() -> c_int;
    /// 3: 24-hour clock, 4: time zone in minutes, 5: summer time.
    pub fn sceSystemServiceParamGetInt(id: c_int, value: *mut c_int) -> c_int;
    pub fn sceSystemServiceLoadExec(path: *const core::ffi::c_char, argv: *const *const core::ffi::c_char) -> c_int;
    pub fn usleep(usec: u32) -> c_int;
}

/// 64 MiB stride per scanout buffer (matches EVO_AGC_SCANOUT_STRIDE = 0x04000000).
pub const FB_BYTES: usize = 1920 * 1080 * 4;
pub const FB_ALIGN: usize = 2 * 1024 * 1024;
pub const FB_STRIDE_BYTES: usize = 0x0400_0000;
pub const FB_ALLOC_BYTES: usize = FB_STRIDE_BYTES * 2;

/// SceVideoOutPixelFormat B8G8R8A8_SRGB = 0x80000000, tiling 0 (standard/linear), aspect 16:9 = 0.
pub const PIXFMT_BGRA8888_SRGB: u32 = 0x8000_0000;
pub const TILING_LINEAR: u32 = 0;
pub const ASPECT_16_9: u32 = 0;

/// SceKernelMemoryType: WB_ONION = 12 (CPU coherent, matches EVO-PLAYER-PS5)
pub const MEM_WC_GARLIC: i32 = 12;
/// SCE_KERNEL_PROT_CPU_RW (0x03) | SCE_KERNEL_PROT_GPU_RW (0x30) = 0x33
pub const PROT_CPU_GPU_RW: i32 = 0x33;
