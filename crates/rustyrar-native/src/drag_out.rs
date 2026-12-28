#![cfg(windows)]

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

type HRESULT = i32;
type ULONG = u32;

#[repr(C)]
struct FORMATETC {
    cf_format: u16,
    ptd: *mut core::ffi::c_void,
    dw_aspect: u32,
    lindex: i32,
    tymed: u32,
}

#[repr(C)]
union STGMEDIUM_U {
    h_global: *mut core::ffi::c_void,
}

#[repr(C)]
struct STGMEDIUM {
    tymed: u32,
    u: STGMEDIUM_U,
    p_unk_for_release: *mut core::ffi::c_void,
}

#[repr(C)]
struct DropFiles {
    p_files: u32,
    pt_x: i32,
    pt_y: i32,
    f_nc: i32,
    f_wide: i32,
}

#[repr(C)]
struct IDataObjectVtbl {
    query_interface: unsafe extern "system" fn(*mut core::ffi::c_void, *const [u8;16], *mut *mut core::ffi::c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut core::ffi::c_void) -> ULONG,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> ULONG,
    get_data: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    get_data_here: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    query_get_data: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC) -> HRESULT,
    get_canonical_format_etc: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC, *mut FORMATETC) -> HRESULT,
    set_data: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC, *const STGMEDIUM, i32) -> HRESULT,
    enum_format_etc: unsafe extern "system" fn(*mut core::ffi::c_void, u32, *mut *mut core::ffi::c_void) -> HRESULT,
    d_advise: unsafe extern "system" fn(*mut core::ffi::c_void, *const FORMATETC, u32, *mut core::ffi::c_void, *mut u32) -> HRESULT,
    d_unadvise: unsafe extern "system" fn(*mut core::ffi::c_void, u32) -> HRESULT,
    enum_d_advise: unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT,
}

#[repr(C)]
struct IDropSourceVtbl {
    query_interface: unsafe extern "system" fn(*mut core::ffi::c_void, *const [u8;16], *mut *mut core::ffi::c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut core::ffi::c_void) -> ULONG,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> ULONG,
    query_continue_drag: unsafe extern "system" fn(*mut core::ffi::c_void, i32, u32) -> HRESULT,
    give_feedback: unsafe extern "system" fn(*mut core::ffi::c_void, u32) -> HRESULT,
}

struct DropSource {
    vtbl: *const IDropSourceVtbl,
    refcount: std::sync::atomic::AtomicU32,
}

// GUIDs
const IID_IDATAOBJECT: [u8;16] = [0x0e,0x01,0x00,0x00, 0x00,0x00, 0x00,0x00, 0xc0,0x00,0x00,0x00,0x00,0x00,0x00,0x46];

unsafe extern "system" fn qs(_this: *mut core::ffi::c_void, _riid: *const [u8;16], ppv: *mut *mut core::ffi::c_void) -> HRESULT {
    if !ppv.is_null() { *ppv = std::ptr::null_mut(); }
    -2147467262
}
unsafe extern "system" fn addref(this: *mut core::ffi::c_void) -> ULONG {
    let ds = this as *mut DropSource;
    (*ds).refcount.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}
unsafe extern "system" fn release(this: *mut core::ffi::c_void) -> ULONG {
    let ds = this as *mut DropSource;
    let c = (*ds).refcount.fetch_sub(1, std::sync::atomic::Ordering::Relaxed) - 1;
    if c == 0 { let _ = Box::from_raw(ds); }
    c
}
// Cancel on Escape, drop when the left button is released.
unsafe extern "system" fn qcd(_this: *mut core::ffi::c_void, esc: i32, keys: u32) -> HRESULT {
    if esc != 0 { 0x0004_0101 } else if keys & 1 == 0 { 0x0004_0100 } else { 0 }
}
unsafe extern "system" fn gf(_this: *mut core::ffi::c_void, _eff: u32) -> HRESULT { 0x0004_0102 }

static DS_VTABLE: IDropSourceVtbl = IDropSourceVtbl {
    query_interface: qs,
    add_ref: addref,
    release,
    query_continue_drag: qcd,
    give_feedback: gf,
};

// externs
#[link(name = "ole32")]
unsafe extern "system" {
    fn OleInitialize(pvreserved: *mut core::ffi::c_void) -> HRESULT;
    fn OleUninitialize();
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateDataObject(pidlfolder: *const core::ffi::c_void, cidl: u32, apidl: *const *const core::ffi::c_void, pdtinner: *mut core::ffi::c_void, riid: *const [u8;16], ppv: *mut *mut core::ffi::c_void) -> HRESULT;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(uflags: u32, dwbytes: usize) -> *mut core::ffi::c_void;
    fn GlobalLock(hmem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GlobalUnlock(hmem: *mut core::ffi::c_void) -> i32;
}

const CF_HDROP: u16 = 15;
const TYMED_HGLOBAL: u32 = 1;
const DROPEFFECT_COPY: u32 = 1;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
    fn GetSystemMetrics(index: i32) -> i32;
}

/// True while the primary mouse button is held, also outside the window.
pub fn button_down() -> bool {
    // SM_SWAPBUTTON swaps the physical buttons for left-handed users.
    unsafe {
        let key = if GetSystemMetrics(23) != 0 { 0x02 } else { 0x01 };
        GetAsyncKeyState(key) < 0
    }
}

pub fn do_drag(files: &[PathBuf]) -> Result<(), String> {
    unsafe {
        // A data object made from real shell items lets Windows draw the file icons
        // and their count next to the pointer.
        let mut pdo = shell_data_object(files);
        if pdo.is_null() {
            let mut data: Vec<u8> = Vec::new();
            let df = DropFiles { p_files: std::mem::size_of::<DropFiles>() as u32, pt_x: 0, pt_y: 0, f_nc: 0, f_wide: 1 };
            let df_bytes = std::slice::from_raw_parts(&df as *const _ as *const u8, std::mem::size_of::<DropFiles>());
            data.extend_from_slice(df_bytes);
            for f in files {
                let w: Vec<u16> = f.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
                data.extend_from_slice(bytes);
            }
            data.extend_from_slice(&[0u8, 0]);

            let hglobal = GlobalAlloc(0x0042, data.len());
            if hglobal.is_null() { return Err("GlobalAlloc failed".into()); }
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() { return Err("GlobalLock failed".into()); }
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
            GlobalUnlock(hglobal);

            pdo = std::ptr::null_mut();
            let hr = SHCreateDataObject(std::ptr::null(), 0, std::ptr::null(), std::ptr::null_mut(), &IID_IDATAOBJECT, &mut pdo);
            if hr < 0 || pdo.is_null() { return Err(format!("SHCreateDataObject failed: 0x{:x}", hr as u32)); }

            let mut fmt = FORMATETC { cf_format: CF_HDROP, ptd: std::ptr::null_mut(), dw_aspect: 1, lindex: -1, tymed: TYMED_HGLOBAL };
            let mut medium = STGMEDIUM { tymed: TYMED_HGLOBAL, u: STGMEDIUM_U { h_global: hglobal }, p_unk_for_release: std::ptr::null_mut() };

            let vtbl = pdo as *mut *const IDataObjectVtbl;
            let set_data = (*(*vtbl)).set_data;
            let hr = set_data(pdo, &fmt, &medium, 1);
            if hr < 0 { return Err(format!("SetData failed: 0x{:x}", hr as u32)); }
        }
        let vtbl = pdo as *mut *const IDataObjectVtbl;

        let ds = Box::into_raw(Box::new(DropSource { vtbl: &DS_VTABLE, refcount: std::sync::atomic::AtomicU32::new(1) }));
        let src = ds as *mut core::ffi::c_void;

        OleInitialize(std::ptr::null_mut());
        let mut effect: u32 = 0;
        let window = GetActiveWindow();
        let mut image = ImageTarget { vtbl: &IMAGE_VTABLE, window, helper: std::ptr::null_mut() };
        let previous = show_image_inside(window, &mut image);
        let hr = SHDoDragDrop(window, pdo, src, DROPEFFECT_COPY, &mut effect);
        restore_target(window, previous, &image);
        OleUninitialize();

        let release = (*(*vtbl)).release;
        release(pdo);
        let _ = release(src);

        if hr < 0 { return Err(format!("DoDragDrop failed: 0x{:x}", hr as u32)); }
        Ok(())
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, title: *const u16, flags: u32) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Yes/No box before a program from an archive runs. "No" is the default.
pub fn confirm(text: &str) -> bool {
    let text = wide(std::ffi::OsStr::new(text));
    let title = wide(std::ffi::OsStr::new("RustyRAR"));
    // MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2, and IDYES is 6.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x4 | 0x30 | 0x100) == 6 }
}

/// Opens a file as a double click in Explorer does.
pub fn shell_open(file: &std::path::Path) -> bool {
    let path = wide(file.as_os_str());
    let dir = file.parent().map(|d| wide(d.as_os_str()));
    let dir_ptr = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
    let null = std::ptr::null();
    // SW_SHOWNORMAL is 1; a result above 32 means success.
    unsafe { ShellExecuteW(std::ptr::null_mut(), null, path.as_ptr(), null, dir_ptr, 1) > 32 }
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ILCreateFromPathW(path: *const u16) -> *mut core::ffi::c_void;
    fn ILFindLastID(pidl: *const core::ffi::c_void) -> *const core::ffi::c_void;
    fn ILFree(pidl: *mut core::ffi::c_void);
    fn SHDoDragDrop(
        hwnd: *mut core::ffi::c_void,
        data: *mut core::ffi::c_void,
        source: *mut core::ffi::c_void,
        allowed: u32,
        effect: *mut u32,
    ) -> HRESULT;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetActiveWindow() -> *mut core::ffi::c_void;
}

/// Data object for files of one folder. Null when they differ or the shell refuses.
unsafe fn shell_data_object(files: &[PathBuf]) -> *mut core::ffi::c_void {
    let mut pdo: *mut core::ffi::c_void = std::ptr::null_mut();
    let Some(parent) = files.first().and_then(|f| f.parent()) else {
        return pdo;
    };
    if files.iter().any(|f| f.parent() != Some(parent)) {
        return pdo;
    }
    unsafe {
        let folder = ILCreateFromPathW(wide(parent.as_os_str()).as_ptr());
        let full: Vec<*mut core::ffi::c_void> =
            files.iter().map(|f| ILCreateFromPathW(wide(f.as_os_str()).as_ptr())).collect();
        if !folder.is_null() && full.iter().all(|p| !p.is_null()) {
            let children: Vec<*const core::ffi::c_void> = full.iter().map(|p| ILFindLastID(*p)).collect();
            let hr = SHCreateDataObject(
                folder,
                children.len() as u32,
                children.as_ptr(),
                std::ptr::null_mut(),
                &IID_IDATAOBJECT,
                &mut pdo,
            );
            if hr < 0 {
                pdo = std::ptr::null_mut();
            }
        }
        for p in full.into_iter().chain(std::iter::once(folder)) {
            if !p.is_null() {
                ILFree(p);
            }
        }
    }
    pdo
}

// Windows draws the drag picture over a window only if that window's drop target
// calls the shell helper, and the window library's target does not. So a small
// target that only draws the picture stands in while our own drag runs.

type Obj = *mut core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct ImageTarget {
    vtbl: *const ImageTargetVtbl,
    window: Obj,
    helper: *mut *const HelperVtbl,
}

#[repr(C)]
struct ImageTargetVtbl {
    query: unsafe extern "system" fn(Obj, *const [u8; 16], *mut Obj) -> HRESULT,
    add_ref: unsafe extern "system" fn(Obj) -> u32,
    release: unsafe extern "system" fn(Obj) -> u32,
    drag_enter: unsafe extern "system" fn(*mut ImageTarget, Obj, u32, Point, *mut u32) -> HRESULT,
    drag_over: unsafe extern "system" fn(*mut ImageTarget, u32, Point, *mut u32) -> HRESULT,
    drag_leave: unsafe extern "system" fn(*mut ImageTarget) -> HRESULT,
    drop: unsafe extern "system" fn(*mut ImageTarget, Obj, u32, Point, *mut u32) -> HRESULT,
}

#[repr(C)]
struct HelperVtbl {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(Obj) -> u32,
    drag_enter: unsafe extern "system" fn(Obj, Obj, Obj, *const Point, u32) -> HRESULT,
    drag_leave: unsafe extern "system" fn(Obj) -> HRESULT,
    drag_over: unsafe extern "system" fn(Obj, *const Point, u32) -> HRESULT,
}

static IMAGE_VTABLE: ImageTargetVtbl = ImageTargetVtbl {
    query: image_query,
    add_ref: image_ref,
    release: image_ref,
    drag_enter: image_enter,
    drag_over: image_over,
    drag_leave: image_leave,
    drop: image_drop,
};

unsafe extern "system" fn image_query(_: Obj, _: *const [u8; 16], out: *mut Obj) -> HRESULT {
    unsafe { *out = std::ptr::null_mut() };
    -2147467262
}

// The object lives on the stack of `do_drag`, so there is nothing to count.
unsafe extern "system" fn image_ref(_: Obj) -> u32 {
    1
}

unsafe extern "system" fn image_enter(t: *mut ImageTarget, data: Obj, _: u32, at: Point, effect: *mut u32) -> HRESULT {
    unsafe {
        *effect = 0;
        let h = (*t).helper;
        ((**h).drag_enter)(h.cast(), (*t).window, data, &at, 0);
    }
    0
}

unsafe extern "system" fn image_over(t: *mut ImageTarget, _: u32, at: Point, effect: *mut u32) -> HRESULT {
    unsafe {
        *effect = 0;
        let h = (*t).helper;
        ((**h).drag_over)(h.cast(), &at, 0);
    }
    0
}

unsafe extern "system" fn image_leave(t: *mut ImageTarget) -> HRESULT {
    unsafe {
        let h = (*t).helper;
        ((**h).drag_leave)(h.cast());
    }
    0
}

unsafe extern "system" fn image_drop(t: *mut ImageTarget, _: Obj, _: u32, _: Point, effect: *mut u32) -> HRESULT {
    unsafe {
        *effect = 0;
        image_leave(t)
    }
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoCreateInstance(clsid: *const [u8; 16], outer: Obj, context: u32, iid: *const [u8; 16], out: *mut Obj) -> HRESULT;
    fn RegisterDragDrop(window: Obj, target: Obj) -> HRESULT;
    fn RevokeDragDrop(window: Obj) -> HRESULT;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetPropW(window: Obj, name: *const u16) -> Obj;
}

/// Puts the picture target on the window and returns the one it replaced.
/// Returns null, and changes nothing, if any step is not possible.
unsafe fn show_image_inside(window: Obj, target: &mut ImageTarget) -> *mut *const HelperVtbl {
    // CLSID_DragDropHelper and IID_IDropTargetHelper differ in the first byte only.
    let mut class: [u8; 16] = [0x8A, 0x27, 0x57, 0x46, 0x1B, 0x41, 0xD2, 0x11, 0x83, 0x9A, 0, 0xC0, 0x4F, 0xD9, 0x18, 0xD0];
    let clsid = class;
    class[0] = 0x8B;
    unsafe {
        // OLE keeps the registered target in this window property.
        let previous = GetPropW(window, wide(std::ffi::OsStr::new("OleDropTargetInterface")).as_ptr());
        if previous.is_null() {
            return std::ptr::null_mut();
        }
        let mut helper: Obj = std::ptr::null_mut();
        if CoCreateInstance(&clsid, std::ptr::null_mut(), 1, &class, &mut helper) < 0 {
            return std::ptr::null_mut();
        }
        target.helper = helper.cast();
        // `IUnknown` methods come first in every table, so this reaches AddRef.
        let previous = previous.cast::<*const ImageTargetVtbl>();
        ((**previous).add_ref)(previous.cast());
        RevokeDragDrop(window);
        RegisterDragDrop(window, (target as *mut ImageTarget).cast());
        previous.cast()
    }
}

/// Gives the window its own drop target back.
unsafe fn restore_target(window: Obj, previous: *mut *const HelperVtbl, image: &ImageTarget) {
    unsafe {
        if !previous.is_null() {
            RevokeDragDrop(window);
            RegisterDragDrop(window, previous.cast());
            ((**previous).release)(previous.cast());
        }
        if !image.helper.is_null() {
            ((**image.helper).release)(image.helper.cast());
        }
    }
}
