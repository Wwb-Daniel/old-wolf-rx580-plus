//! A second direct queue for the title's compute queues
//! (`VICTORY_COMPUTE_QUEUE=1`; off by default). Ported from Darner / CNF's
//! `queues.rs` so AMD Polaris (RX 580) Async Compute Engines (ACEs) can overlap
//! plain compute submissions against prior graphics work without altering visuals.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::HostList;

thread_local! {
    static CURRENT_TITLE_KIND: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Runs `f` with the active title queue kind recorded for `Ask::new`.
pub(crate) fn with_title_kind<R>(kind: Option<u32>, f: impl FnOnce() -> R) -> R {
    let prev = CURRENT_TITLE_KIND.replace(kind);
    let out = f();
    CURRENT_TITLE_KIND.set(prev);
    out
}

pub(crate) fn current_title_kind() -> Option<u32> {
    CURRENT_TITLE_KIND.get()
}

/// Whether the title's compute queues' plain submissions run on a second
/// direct queue (`VICTORY_COMPUTE_QUEUE=1`; off by default).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_COMPUTE_QUEUE").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!(
                "title compute queues' plain submissions run on a second direct queue (VICTORY_COMPUTE_QUEUE=1)"
            );
        }
        on
    })
}

const TITLE_COMPUTE: u32 = 2;
const TITLE_DIRECT: u32 = 0;

pub(crate) const KEPT_STEPS: u8 = 1;
pub(crate) const KEPT_CARD: u8 = 2;
pub(crate) const KEPT_UPLOADS: u8 = 16;
pub(crate) const KEPT_BACKS: u8 = 32;
pub(crate) const KEPT_TWINS: u8 = 64;

pub(crate) const WHY_MAIN: usize = 0;
pub(crate) const WHY_TEXTURE: usize = 1;

#[derive(Debug)]
pub(crate) struct Ask {
    kind: Option<u32>,
    pub(crate) kept: u8,
    textures: Vec<usize>,
}

impl Ask {
    pub(crate) fn new(kind: Option<u32>, mut kept: u8, runs: &[&HostList]) -> Ask {
        let mut textures = Vec::new();
        for list in runs {
            textures.extend(list.states.lock().unwrap_or_else(|e| e.into_inner()).keys().copied());
            if !list.twins.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                kept |= KEPT_TWINS;
            }
            let deferred = list.deferred();
            if !deferred.texture_backs.is_empty() {
                kept |= KEPT_BACKS;
            }
            for step in &deferred.copies {
                if matches!(step, super::Step::Texture(_)) {
                    kept |= KEPT_UPLOADS;
                }
            }
        }
        textures.sort_unstable();
        textures.dedup();
        Ask { kind, kept, textures }
    }

    fn compute(&self) -> bool {
        self.kind == Some(TITLE_COMPUTE) && self.kept == 0
    }

    fn plain_direct(&self) -> bool {
        self.kind == Some(TITLE_DIRECT) && self.kept == 0
    }
}

struct Queues {
    compute: ID3D12CommandQueue,
    done: ID3D12Fence,
    mark: ID3D12Fence,
    main: usize,
    state: Mutex<State>,
}

// SAFETY: D3D12 command queues and fences are free-threaded.
unsafe impl Send for Queues {}
unsafe impl Sync for Queues {}

#[derive(Default)]
struct State {
    done: u64,
    marks: u64,
    textures: HashMap<usize, u64>,
}

static QUEUES: OnceLock<Option<Queues>> = OnceLock::new();
static DIRTY: AtomicBool = AtomicBool::new(true);
static STATS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const SENT: usize = 0;
const FREE: usize = 1;
const WAIT_MAIN: usize = 2;
const WAIT_TEX: usize = 3;
const PLAIN_DIRECT: usize = 4;

pub(crate) fn init(device: &ID3D12Device, main: &ID3D12CommandQueue) {
    if !on() {
        return;
    }
    QUEUES.get_or_init(|| {
        // SAFETY: plain D3D12 object creation on a live device.
        let made = unsafe {
            (|| -> windows::core::Result<(ID3D12CommandQueue, ID3D12Fence, ID3D12Fence)> {
                let compute: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })?;
                let done: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
                let mark: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
                Ok((compute, done, mark))
            })()
        };
        match made {
            Ok((compute, done, mark)) => {
                unsafe {
                    let _ = compute.SetName(windows::core::w!("victory title compute queue"));
                }
                Some(Queues {
                    compute,
                    done,
                    mark,
                    main: main.as_raw() as usize,
                    state: Mutex::new(State::default()),
                })
            }
            Err(e) => {
                tracing::warn!(error = %e, "VICTORY_COMPUTE_QUEUE=1: second direct queue could not be made");
                None
            }
        }
    });
}

fn queues() -> Option<&'static Queues> {
    if !on() {
        return None;
    }
    QUEUES.get().and_then(Option::as_ref)
}

/// Marks the main direct queue dirty whenever internal layer work is submitted
/// directly to it outside [`send`].
#[inline]
pub(crate) fn mark_dirty(queue: &ID3D12CommandQueue) {
    if let Some(q) = queues()
        && queue.as_raw() as usize == q.main
    {
        DIRTY.store(true, Ordering::Release);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    Main { plain: bool },
    Compute { wait: Option<usize> },
}

pub(crate) fn route(ask: &Ask, dirty: bool, completed: u64, textures: &HashMap<usize, u64>) -> Route {
    if !ask.compute() {
        return Route::Main { plain: ask.plain_direct() };
    }
    let wait = if dirty {
        Some(WHY_MAIN)
    } else if ask.textures.iter().any(|t| textures.get(t).is_some_and(|&v| v > completed)) {
        Some(WHY_TEXTURE)
    } else {
        None
    };
    Route::Compute { wait }
}

/// Sends a late submission on either `main` or the second compute queue,
/// keeping `fence` monotonic on `main`.
///
/// # Safety
/// Closed lists; `fence` is the host fence and `value` its next monotonic value.
pub(crate) unsafe fn send(
    main: &ID3D12CommandQueue,
    fence: &ID3D12Fence,
    value: u64,
    lists: &[Option<ID3D12CommandList>],
    cuts: &[usize],
    ask: Option<&Ask>,
) -> windows::core::Result<()> {
    let execute = |queue: &ID3D12CommandQueue| {
        let mut from = 0;
        for &to in cuts.iter().chain([&lists.len()]) {
            // SAFETY: caller's closed lists.
            unsafe { queue.ExecuteCommandLists(&lists[from..to]) };
            from = to;
        }
    };
    let (Some(q), Some(ask)) = (queues(), ask) else {
        mark_dirty(main);
        execute(main);
        return unsafe { main.Signal(fence, value) };
    };
    let mut state = q.state.lock().unwrap_or_else(|e| e.into_inner());
    let completed = unsafe { fence.GetCompletedValue() };
    let dirty = DIRTY.load(Ordering::Acquire);
    match route(ask, dirty, completed, &state.textures) {
        Route::Main { plain } => {
            if plain {
                STATS[PLAIN_DIRECT].fetch_add(1, Ordering::Relaxed);
            } else {
                DIRTY.store(true, Ordering::Release);
            }
            execute(main);
            let signalled = unsafe { main.Signal(fence, value) };
            if plain {
                state.textures.retain(|_, v| *v > completed);
                for &t in &ask.textures {
                    state.textures.insert(t, value);
                }
            }
            signalled
        }
        Route::Compute { wait } => {
            STATS[SENT].fetch_add(1, Ordering::Relaxed);
            match wait {
                Some(why) => {
                    STATS[if why == WHY_MAIN { WAIT_MAIN } else { WAIT_TEX }].fetch_add(1, Ordering::Relaxed);
                    DIRTY.store(false, Ordering::Release);
                    state.marks += 1;
                    unsafe {
                        main.Signal(&q.mark, state.marks)?;
                        q.compute.Wait(&q.mark, state.marks)?;
                    }
                    state.textures.clear();
                }
                None => {
                    STATS[FREE].fetch_add(1, Ordering::Relaxed);
                }
            }
            execute(&q.compute);
            state.done += 1;
            unsafe {
                q.compute.Signal(&q.done, state.done)?;
                main.Wait(&q.done, state.done)?;
                main.Signal(fence, value)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: Option<u32>, kept: u8, textures: &[usize]) -> Ask {
        Ask {
            kind,
            kept,
            textures: textures.to_vec(),
        }
    }

    #[test]
    fn only_plain_compute_submissions_go_to_second_queue() {
        let none = HashMap::new();
        assert_eq!(route(&ask(Some(0), 0, &[]), false, 0, &none), Route::Main { plain: true });
        assert_eq!(route(&ask(Some(0), KEPT_CARD, &[]), false, 0, &none), Route::Main { plain: false });
        assert_eq!(route(&ask(Some(2), KEPT_UPLOADS, &[]), false, 0, &none), Route::Main { plain: false });
        assert_eq!(route(&ask(Some(2), 0, &[]), false, 0, &none), Route::Compute { wait: None });
    }

    #[test]
    fn compute_submission_waits_on_dirty_or_shared_texture() {
        let mut textures = HashMap::new();
        textures.insert(0x100, 5);
        assert_eq!(route(&ask(Some(2), 0, &[]), true, 0, &textures), Route::Compute { wait: Some(WHY_MAIN) });
        assert_eq!(route(&ask(Some(2), 0, &[0x100]), false, 4, &textures), Route::Compute { wait: Some(WHY_TEXTURE) });
        assert_eq!(route(&ask(Some(2), 0, &[0x100]), false, 5, &textures), Route::Compute { wait: None });
    }
}
