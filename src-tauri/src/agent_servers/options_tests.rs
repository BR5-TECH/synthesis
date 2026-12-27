use super::options::{parse, Options};
use crate::agent_memory::StoreChoice;

// APS-FR-AFDS, APS-FR-DSDP, APS-FR-HDHT, AGS-FR-AQXY, AGS-FR-VSWM: only its option
// turns a server on, it takes a loopback address alone, and the memory option
// needs one of them.
#[test]
fn the_start_options_are_checked() {
    let on = |acp: &str, agui: &str, memory| {
        Ok(Some(Options { acp: acp.parse().ok(), agui: agui.parse().ok(), memory }))
    };
    for (args, expected) in [
        ("", Ok(None)),
        ("serve", Ok(None)),
        ("serve --acp-server 127.0.0.1:0", on("127.0.0.1:0", "", StoreChoice::Sqlite)),
        ("--acp-server [::1]:9", on("[::1]:9", "", StoreChoice::Sqlite)),
        ("--acp-server 127.0.0.1:0 --acp-memory off", on("127.0.0.1:0", "", StoreChoice::Off)),
        (
            "--acp-memory in_memory --acp-server 127.0.0.1:0",
            on("127.0.0.1:0", "", StoreChoice::InMemory),
        ),
        ("--agui-server 127.0.0.1:7", on("", "127.0.0.1:7", StoreChoice::Sqlite)),
        (
            "--agui-server 127.0.0.1:7 --acp-server 127.0.0.1:8 --acp-memory off",
            on("127.0.0.1:8", "127.0.0.1:7", StoreChoice::Off),
        ),
        (
            "--agui-server 127.0.0.1:7 --acp-memory in_memory",
            on("", "127.0.0.1:7", StoreChoice::InMemory),
        ),
        ("--agui-server 0.0.0.0:1", Err(())),
        ("--acp-server", Err(())),
        ("--acp-server 0.0.0.0:1", Err(())),
        ("--acp-server 192.168.1.4:1", Err(())),
        ("--acp-server localhost", Err(())),
        ("--acp-server 127.0.0.1:0 --acp-memory disk", Err(())),
        ("--acp-memory off", Err(())),
    ] {
        let args_list: Vec<String> = args.split_whitespace().map(str::to_string).collect();
        assert_eq!(parse(&args_list).map_err(|_| ()), expected, "{args}");
    }
}
