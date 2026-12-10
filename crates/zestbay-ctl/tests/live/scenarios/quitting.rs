use super::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_failing_request_does_not_cancel_a_quit() {
    let mut sandbox = Sandbox::start("quitting", "silent");
    let socket = sandbox.socket();
    let quit = std::thread::spawn({
        let socket = socket.clone();
        move || zestbay_ctl::call(&socket, &Request::Quit, Duration::from_secs(5))
    });
    std::thread::sleep(Duration::from_millis(3));
    let failing: Vec<_> = (0..8)
        .map(|_| {
            let socket = socket.clone();
            std::thread::spawn(move || {
                let node = "no such node".to_string();
                zestbay_ctl::call(&socket, &Request::Node { node }, Duration::from_secs(5))
            })
        })
        .collect();
    assert!(quit.join().unwrap().is_ok_and(|reply| reply.ok), "the quit was refused");
    for request in failing {
        let _ = request.join();
    }
    sandbox.wait_for_exit();
}
