//! The graphics card, as far as the log and a film that's held up need it. What it's asked is asked
//! on a thread of its own: a card that's busy may take its time to answer.

use windows::{
    Win32::{
        Foundation::{HANDLE, NTSTATUS},
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
            IDXGIAdapter1, IDXGIAdapter3, IDXGIFactory1,
        },
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Threading::GetCurrentProcess,
        },
    },
    core::{Interface, Result, s, w},
};

const MB: u64 = 1 << 20;

/// The first is the one that Windows draws with, and mpv too.
fn all() -> Result<Vec<IDXGIAdapter1>> {
    // SAFETY: no more than queries.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    // SAFETY: as above.
    let some = (0..).map_while(|at| unsafe { factory.EnumAdapters1(at) }.ok());
    Ok(some.collect())
}

/// Their names and how much memory of their own they have.
pub(crate) fn log_names() {
    std::thread::spawn(|| tracing::info!("graphics cards: {}", names()));
}

/// How much of its memory this app has, and how much Windows lets it have now. With more than
/// that, what it draws with is moved out of the card and back in.
pub(crate) fn log_memory() {
    std::thread::spawn(|| {
        if let Some((used, may)) = memory() {
            tracing::info!("of the graphics card's memory: {used} MB used of {may}");
        }
    });
}

fn names() -> String {
    let name = |card: IDXGIAdapter1| {
        // SAFETY: a query.
        let about = unsafe { card.GetDesc1() }.ok()?;
        // What's behind its end is anything.
        let name = about.Description.split(|unit| *unit == 0).next()?;
        let name = String::from_utf16_lossy(name);
        let memory = about.DedicatedVideoMemory as u64 / MB;
        Some(format!("{} ({memory} MB)", name))
    };
    let names: Vec<_> = all().into_iter().flatten().filter_map(name).collect();
    names.join(", ")
}

fn memory() -> Option<(u64, u64)> {
    let card = all().ok()?.into_iter().next()?;
    let card: IDXGIAdapter3 = card.cast().ok()?;
    let mut now = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: a query, into a place of ours.
    unsafe { card.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut now) }.ok()?;
    Some((now.CurrentUsage / MB, now.Budget / MB))
}

/// Has the card do this app's work before that of others, or as usual again. A film is little
/// work, and late with it at once. Windows may say no.
pub fn first(first: bool) {
    /// `D3DKMT_SCHEDULINGPRIORITYCLASS`.
    const NORMAL: i32 = 2;
    const ABOVE_NORMAL: i32 = 3;
    type Set = unsafe extern "system" fn(HANDLE, i32) -> NTSTATUS;
    // Looked for: a Windows without it, or Wine, wouldn't start the app at all.
    // SAFETY: gdi32 stays loaded with the app's window, and that's what the function takes.
    let set = unsafe {
        let gdi = GetModuleHandleW(w!("gdi32.dll"));
        let set = gdi.map(|gdi| GetProcAddress(gdi, s!("D3DKMTSetProcessSchedulingPriorityClass")));
        set.ok()
            .flatten()
            .map(|set| std::mem::transmute::<_, Set>(set))
    };
    let Some(set) = set else {
        return;
    };
    let class = if first { ABOVE_NORMAL } else { NORMAL };
    // SAFETY: this process, and one of its classes.
    let said = unsafe { set(GetCurrentProcess(), class) };
    match said.ok() {
        Ok(()) => tracing::info!("before others on the graphics card: {first}"),
        Err(error) => tracing::info!("before others on the graphics card: {first}, {error}"),
    }
}
