use super::*;
use crate::tests::keys;
use core::prelude::v1::test;

// r[verify agent.presence]
// r[verify agent.identity]
// r[verify agent.live]
// r[verify agent.interaction]
// r[verify agent.undo]
#[gpui::test]
fn collaborators_and_activity(cx: &mut TestAppContext) {
    let project = Project::open("../../example/neon/format").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    cx.run_until_parked();
    view.update(cx,|v,cx|{
    for id in 1..=2{
        v.agents.peers.insert(id,Peer{name:format!("Agent {id} · same"),view:String::new(),selection:BTreeSet::new()});
    }
    v.selected=Some("proxy-a".into());
    let mut args=json!({"view":v.project.name,"revision":v.agents.revision,"ids":["proxy-b"],"reason":"Align proxies"});
    v.agent_call(2,"nuanced_select",&args).unwrap();
    let before=v.project.layout.clone();
    args["updates"]=json!([{"id":"proxy-a","x":842,"y":120},{"id":"missing","expanded":true}]);
    assert!(v.agent_call(1,"nuanced_layout",&args).is_err());
    assert!(v.project.layout.same_authored(&before));
    args["updates"]=json!([{"id":"proxy-a","x":842,"y":120}]);
    v.agent_call(1,"nuanced_layout",&args).unwrap();
    assert_eq!(v.project.layout.places["proxy-a"],pt(842.,120.));
    assert_eq!(v.selected.as_deref(),Some("proxy-a"));
    assert!(v.agents.peers[&1].selection.contains("proxy-a"));
    assert!(v.agents.peers[&2].selection.contains("proxy-b"));
    assert!(v.agent_call(2,"nuanced_layout",&args).is_err());
    let rename=json!({"view":v.project.name,"revision":v.agents.revision,"id":"proxy-a","label":"My proxy","reason":"Clarify name"});
    v.agent_call(2,"nuanced_rename",&rename).unwrap();
    assert_ne!(v.agents.changes[0].author,v.agents.changes[1].author);
    assert!(!v.agents.changes[0].diff.contains("My proxy"));
    v.agents.peers.clear();
    v.edit(|l|l.toggle("proxy-b"));
    cx.notify();
 });
    keys(
        cx,
        "ctrl-shift-p a g e n t space a c t i v i t y enter a l i g n enter",
    );
    view.update(cx, |v, _| {
        assert!(v.status.starts_with("Undid Agent 1"), "{}", v.status);
        assert_ne!(
            v.project.layout.places.get("proxy-a"),
            Some(&pt(842., 120.))
        );
        assert_eq!(v.project.model.nodes["proxy-a"].label, "My proxy");
    });
}

#[test]
fn protocol_requires_initialization_and_skips_notifications() {
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"clientInfo":{"name":"demo"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":"list","method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nuanced_inspect"}}),
    ];
    let input = requests
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();
    let (tx, rx) = async_channel::bounded(2);
    let worker = std::thread::spawn(move || {
        let mut output = vec![];
        protocol::serve(input.as_bytes(), &mut output, 7, &tx).unwrap();
        String::from_utf8(output).unwrap()
    });
    assert!(
        matches!(rx.recv_blocking().unwrap(),protocol::Event::Join(7,name) if name=="Agent 7 · demo")
    );
    let protocol::Event::Call(7, tool, _, reply) = rx.recv_blocking().unwrap() else {
        panic!()
    };
    assert_eq!(tool, "nuanced_inspect");
    reply
        .send_blocking(Ok(Reply::Text(json!({"revision":4}))))
        .unwrap();
    let messages: Vec<Value> = worker
        .join()
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(messages.len(), 4);
    assert!(messages[0]["error"].is_object());
    assert_eq!(messages[2]["id"], "list");
    assert_eq!(messages[2]["result"]["tools"].as_array().unwrap().len(), 8);
    assert_eq!(
        messages[3]["result"]["content"][0]["text"],
        r#"{"revision":4}"#
    );
}

#[cfg(unix)]
#[test]
fn closing_access_revokes_socket_and_live_session() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };
    let (server, rx) = socket::Server::open().unwrap();
    let config: Value = serde_json::from_str(&server.config).unwrap();
    let path = config["mcpServers"]["nuanced"]["args"][1].as_str().unwrap();
    let mut stream = UnixStream::connect(path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    writeln!(stream,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"demo"}}})).unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    assert!(line.contains("serverInfo"));
    assert!(matches!(rx.try_recv(), Ok(protocol::Event::Join(..))));
    drop(server);
    assert_eq!(stream.read(&mut [0; 1]).unwrap(), 0);
    assert!(UnixStream::connect(path).is_err());
}
