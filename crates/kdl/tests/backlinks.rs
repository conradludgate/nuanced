use nuanced_kdl::Project;
use std::fs;

// r[verify backlinks.discovery]
// r[verify backlinks.relocation]
#[test]
fn scoped_annotations_follow_moves_without_touching_diagrams() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let model = r#"nuanced draft-1
template proxy { component auth }
model west { component a template=proxy id=inst_a; component b template=proxy }
layout one model=west {}
layout two model=west {}
"#;
    fs::write(root.join("diagram.kdl"), model).unwrap();
    fs::write(root.join("guide.md"),"## All proxies\n<!-- documents: @proxy -->\n## West\n<!-- documents: west/a -->\n```\n<!-- documents: west/a -->\n```").unwrap();
    fs::write(root.join("worker.rs"),"// @implements(\"id:inst_a\")\nfn serve() {}\n#[nuanced::implements(\"@proxy/auth\")]\nfn login() {}").unwrap();
    fs::create_dir(root.join("target")).unwrap();
    fs::write(root.join("target/test.md"), "<!-- documents: @proxy -->").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("guide.md"), root.join("link.md")).unwrap();
    let mut p = Project::open(root).unwrap();
    p.switch("one").unwrap();
    let a = p.backlink_query("a").unwrap();
    let hits = a.discover().unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].summary, "All proxies");
    assert_eq!(hits[1].location.line, 4);
    assert_eq!(hits[2].summary, "fn serve() {}");
    assert_eq!(p.backlink_query("b").unwrap().discover().unwrap().len(), 1);
    let login = p.backlink_query("b.auth").unwrap().discover().unwrap();
    assert_eq!(login[0].location.line, 3);
    p.switch("two").unwrap();
    assert_eq!(p.backlink_query("a").unwrap().discover().unwrap(), hits);
    p.switch("@proxy").unwrap();
    assert_eq!(p.backlink_query("auth").unwrap().discover().unwrap(), login);
    fs::rename(root.join("worker.rs"), root.join("moved.rs")).unwrap();
    fs::write(
        root.join("moved.rs"),
        "\n\n// @implements(\"id:inst_a\")\nfn serve() {}",
    )
    .unwrap();
    let moved = a.discover().unwrap();
    assert_eq!(moved.len(), 3);
    assert_eq!(moved[2].location.line, 3);
    assert!(moved[2].location.path.ends_with("moved.rs"));
    assert!(
        p.backlink_query("auth")
            .unwrap()
            .discover()
            .unwrap()
            .is_empty()
    );
    assert!(!p.dirty());
    assert_eq!(fs::read_to_string(root.join("diagram.kdl")).unwrap(), model);
}
