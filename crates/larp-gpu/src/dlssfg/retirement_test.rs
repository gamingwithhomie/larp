//! Opt-in D3D12 regression using the real display-copy submission and retirement paths.
use super::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2,
};

#[test]
#[ignore = "requires a D3D12 device; run this test in isolation"]
fn display_copy_source_is_busy_until_its_own_fence_completes() {
    larp_core::logging::init();
    let host = crate::host::host().expect("D3D12 host");
    let queue = host.graphics_queue_for_test();
    let format = DXGI_FORMAT_R8G8B8A8_UNORM;
    let size = [64, 64];
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: size[0],
        Height: size[1],
        Format: format,
        BufferCount: 2,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        ..Default::default()
    };
    // SAFETY: a live DIRECT queue and a valid two-buffer composition chain; no window is needed.
    let chain = unsafe {
        let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        factory
            .CreateSwapChainForComposition(queue, &desc, None)
            .unwrap()
    };
    let mut p = Presenting::new(host, &chain.cast().unwrap(), (size, format)).unwrap();
    // Two other sets are still owned by queued batches. Only the displayed source
    // can become writable in this test, whether it is the current set or a spare.
    let [a, b] = std::array::from_fn(|_| {
        p.pictures = None;
        p.pictures_for(size, format, 3, &[]).unwrap()
    });
    p.pictures = None;
    let source = p.pictures_for(size, format, 3, &[]).unwrap();
    let id = Arc::as_ptr(&source);
    p.spare = [Some(a.clone()), Some(b.clone())];

    assert!(p.run(host, CARD_SHOWN, |_, _| {}));
    p.retire(Box::new(source.clone()));
    let generation = p.sent;
    p.wait();
    assert_eq!(p.reclaim_finished(), generation);

    // Block the graphics queue before the real copy. Always unblock on unwind.
    struct Gate(ID3D12Fence);
    impl Drop for Gate {
        fn drop(&mut self) {
            // SAFETY: a live fence, signalled from the CPU to release the queue.
            unsafe { self.0.Signal(1) }.expect("release queue gate");
        }
    }
    let (submitted, completed_while_blocked, current_reused, spare_reused) = {
        // SAFETY: both objects belong to the same live D3D12 device.
        let gate = Gate(unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap());
        // SAFETY: the CPU releases this wait when the guard leaves scope.
        unsafe { queue.Wait(&gate.0, 1) }.unwrap();
        let submitted = p.submit_show(host, Shown::Generated(0), source);
        let completed = p.reclaim_finished();
        let current_reused = select_writable(&mut p.pictures, &mut p.spare);
        std::mem::swap(&mut p.pictures, &mut p.spare[0]);
        let spare_reused = select_writable(&mut p.pictures, &mut p.spare);
        (submitted, completed, current_reused, spare_reused)
    };
    // Finish even on a regression before assertions can unwind GPU owners.
    p.wait();
    assert!(submitted);
    assert_eq!(p.sent, generation + 1);
    assert_eq!(completed_while_blocked, generation);
    assert!(!current_reused);
    assert!(!spare_reused);
    assert_eq!(p.reclaim_finished(), generation + 1);
    assert!(select_writable(&mut p.pictures, &mut p.spare));
    assert_eq!(Arc::as_ptr(p.pictures.as_ref().unwrap()), id);
    if crate::host::d3d12_debug_on() {
        host.device
            .cast::<windows::Win32::Graphics::Direct3D12::ID3D12InfoQueue>()
            .expect("debug layer requested");
        assert_eq!(host.log_messages(), None);
    }
}
