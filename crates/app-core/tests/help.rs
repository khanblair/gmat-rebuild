//! GMAT help pages: page text, search, unsafe names, and `help.search` through the session.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionError, ActionOutput, ActionSession, CallOutcome};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::{HelpBlock, HelpError, HelpLibrary, help_page_for};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary engine folder with `docs/help/html` inside it.
struct Fixture {
    root: PathBuf,
    help: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-help-{label}-{}-{id}",
            std::process::id()
        ));
        let help = root.join("docs").join("help").join("html");
        fs::create_dir_all(&help).expect("create help folder");
        Self { root, help }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.help.join(format!("{name}.html")), bytes).expect("write help page");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn library(fixture: &Fixture) -> HelpLibrary {
    HelpLibrary::open(fixture.help.clone())
}

#[test]
fn page_becomes_blocks() {
    let fx = Fixture::new("blocks");
    fx.write(
        "Achieve",
        b"<html><head><title>Achieve command</title><script>var x = 1 < 2;</script></head><body>
<h1>Achieve</h1>
<p>Runs a   targeter
on   two lines.</p>
<ul><li>First item</li><li>Second item</li></ul>
<pre>Create Spacecraft sat;
  GMAT sat.SMA = 7000;
</pre>
</body></html>",
    );
    let page = library(&fx).page("Achieve").expect("page");
    assert_eq!(page.name, "Achieve");
    assert_eq!(page.title, "Achieve command");
    assert_eq!(
        page.blocks,
        vec![
            HelpBlock::Heading("Achieve".to_string()),
            HelpBlock::Paragraph("Runs a targeter on two lines.".to_string()),
            HelpBlock::ListItem("First item".to_string()),
            HelpBlock::ListItem("Second item".to_string()),
            HelpBlock::Code("Create Spacecraft sat;\n  GMAT sat.SMA = 7000;".to_string()),
        ]
    );
}

#[test]
fn title_falls_back_to_the_page_name() {
    let fx = Fixture::new("no-title");
    fx.write("Bare", b"<p>Just text.</p>");
    let page = library(&fx).page("Bare").expect("page");
    assert_eq!(page.title, "Bare");
    assert_eq!(
        page.blocks,
        vec![HelpBlock::Paragraph("Just text.".to_string())]
    );
}

#[test]
fn entities_and_latin1_bytes_are_decoded() {
    let fx = Fixture::new("entities");
    fx.write(
        "Entities",
        b"<p>A &amp; B &lt;tag&gt; &#65;&#x42; &copy; 1&nbsp;2 &unknown; &#xZZ; &#1114112;</p><p>caf\xe9</p>",
    );
    let page = library(&fx).page("Entities").expect("page");
    assert_eq!(
        page.blocks,
        vec![
            HelpBlock::Paragraph(
                "A & B <tag> AB \u{a9} 1 2 &unknown; &#xZZ; &#1114112;".to_string()
            ),
            HelpBlock::Paragraph("caf\u{e9}".to_string()),
        ]
    );
}

#[test]
fn navigation_blocks_are_dropped() {
    let fx = Fixture::new("nav");
    fx.write(
        "Nav",
        b"<html><head><title>Nav</title></head><body>
<div class=\"navheader\"><table><tr><td>Prev</td></tr></table></div>
<p>Kept text</p>
<div class=\"navfooter\"><div>Next</div></div>
<div class=\"navfooter\">Tail</div>
</body></html>",
    );
    let page = library(&fx).page("Nav").expect("page");
    assert_eq!(
        page.blocks,
        vec![HelpBlock::Paragraph("Kept text".to_string())]
    );
}

#[test]
fn broken_markup_gives_text_without_panic() {
    let fx = Fixture::new("broken");
    fx.write(
        "Broken",
        b"<p>Unclosed <b>bold <i>text <p>next para <pre>code with no end",
    );
    fx.write("Tail", b"<p>ok</p><a href=\"x");
    fx.write("Comment", b"<p>first</p><!-- never closed");
    let mut deep = "<div>".repeat(5000);
    deep.push_str("deep text");
    fx.write("Deep", deep.as_bytes());

    let lib = library(&fx);
    assert_eq!(
        lib.page("Broken").expect("page").blocks,
        vec![
            HelpBlock::Paragraph("Unclosed bold text".to_string()),
            HelpBlock::Paragraph("next para".to_string()),
            HelpBlock::Code("code with no end".to_string()),
        ]
    );
    assert_eq!(
        lib.page("Tail").expect("page").blocks,
        vec![HelpBlock::Paragraph("ok".to_string())]
    );
    assert_eq!(
        lib.page("Comment").expect("page").blocks,
        vec![HelpBlock::Paragraph("first".to_string())]
    );
    assert_eq!(
        lib.page("Deep").expect("page").blocks,
        vec![HelpBlock::Paragraph("deep text".to_string())]
    );
}

#[test]
fn search_ranks_title_matches_first_and_applies_the_limit() {
    let fx = Fixture::new("search");
    fx.write(
        "Spacecraft",
        b"<title>Spacecraft</title><p>Defines an orbit state.</p>",
    );
    fx.write(
        "Propagate",
        b"<title>Propagate</title><p>Spacecraft propagate command.</p>",
    );
    fx.write(
        "Thruster",
        b"<title>Thruster</title><p>Burns fuel for the spacecraft.</p>",
    );
    for index in 0..25 {
        fx.write(
            &format!("Widget{index:02}"),
            format!("<title>Widget {index}</title><p>A widget.</p>").as_bytes(),
        );
    }
    let lib = library(&fx);

    let hits = lib.search("SPACECRAFT", 10).expect("search");
    let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
    assert_eq!(names, vec!["Spacecraft", "Propagate", "Thruster"]);
    for hit in &hits {
        assert!(hit.excerpt.to_lowercase().contains("spacecraft"));
        assert!(hit.excerpt.chars().count() <= 200);
    }

    let both = lib.search("spacecraft orbit", 10).expect("search");
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].name, "Spacecraft");

    assert!(lib.search("", 10).expect("search").is_empty());
    assert!(lib.search("widget", 0).expect("search").is_empty());
    assert_eq!(lib.search("widget", 50).expect("search").len(), 20);
    assert_eq!(lib.search("widget", 2).expect("search").len(), 2);
}

#[test]
fn unsafe_page_names_are_refused() {
    let fx = Fixture::new("unsafe");
    fx.write("Achieve", b"<p>Targeter.</p>");
    fs::write(fx.root.join("secret.html"), b"<p>secret outside</p>").expect("outside file");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(fx.root.join("secret.html"), fx.help.join("Link.html"))
            .expect("symlink");
    }

    let lib = library(&fx);
    for name in ["../secret", "a/b", "", "Achieve.html", "Achieve ", "x\0y"] {
        assert!(
            matches!(lib.page(name), Err(HelpError::UnknownPage(_))),
            "name {name:?} must be refused"
        );
    }
    #[cfg(unix)]
    {
        assert!(matches!(lib.page("Link"), Err(HelpError::UnknownPage(_))));
        assert!(lib.search("secret", 5).expect("search").is_empty());
    }
    assert_eq!(lib.page("Achieve").expect("page").title, "Achieve");
}

#[test]
fn missing_folder_says_help_is_not_installed() {
    let fx = Fixture::new("missing");
    let missing = HelpLibrary::open(fx.root.join("no-such-folder"));
    assert!(matches!(
        missing.page("Achieve"),
        Err(HelpError::NotInstalled)
    ));
    let err = missing.search("targeter", 5).expect_err("no folder");
    assert_eq!(err.to_string(), "help is not installed");
    let from_engine = HelpLibrary::from_engine_dir(&fx.root.join("no-engine"));
    assert!(matches!(
        from_engine.page("Achieve"),
        Err(HelpError::NotInstalled)
    ));
}

#[test]
fn page_for_a_type_or_command() {
    assert_eq!(help_page_for("Spacecraft"), "Spacecraft");
    assert_eq!(help_page_for("spacecraft"), "Spacecraft");
    assert_eq!(help_page_for("GroundTrackPlot"), "GroundTrack");
    assert_eq!(help_page_for("GetEphemStates"), "GetEphemStates_Function");
    assert_eq!(help_page_for("NoSuchThing"), "index");
    assert_eq!(help_page_for(""), "index");
}

#[test]
fn help_search_action_runs_through_the_session() {
    let fx = Fixture::new("action");
    fx.write(
        "Achieve",
        b"<title>Achieve</title><p>Targeter for Achieve.</p>",
    );
    let audit = Arc::new(
        AuditLog::open(fx.root.join("audit.log"), RotationConfig::default()).expect("audit"),
    );

    let workspace = fx.root.join("workspace");
    fs::create_dir_all(&workspace).expect("workspace");
    let session = ActionSession::new(workspace.clone(), Arc::clone(&audit))
        .expect("session")
        .with_engine_paths(fx.root.join("host"), fx.root.clone());
    let agent = session.agent_handle();

    let outcome = agent
        .call("help.search", json!({ "query": "targeter" }))
        .expect("search call");
    let CallOutcome::Completed {
        output: ActionOutput::HelpSearch(found),
    } = outcome
    else {
        panic!("expected a completed help search");
    };
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].name, "Achieve");
    assert!(found.page.is_none());

    let page = session
        .run_as_user("help_search", json!({ "query": "", "page": "Achieve" }))
        .expect("page call");
    let ActionOutput::HelpSearch(page) = page else {
        panic!("expected a help search output");
    };
    let text = page.page.expect("page text");
    assert_eq!(text.text, "Targeter for Achieve.");
    assert!(!text.truncated);

    let refused = agent
        .call("help.search", json!({ "query": "x", "page": "../secret" }))
        .expect_err("unsafe page");
    assert!(matches!(
        refused,
        ActionError::Help(HelpError::UnknownPage(_))
    ));

    let bare_workspace = fx.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).expect("bare workspace");
    let bare = ActionSession::new(bare_workspace, audit).expect("bare session");
    let missing = bare
        .agent_handle()
        .call("help.search", json!({ "query": "targeter" }))
        .expect_err("no engine paths");
    assert_eq!(missing.to_string(), "help is not installed");
    assert!(bare.help_library().is_none());
    assert!(session.help_library().is_some());
}

/// Reads real pages of the engine help folder, when it is built. Returns early when it is not.
#[test]
fn real_help_pages_read_as_text() {
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/engine");
    let library = HelpLibrary::from_engine_dir(&engine);
    for name in ["Achieve", "Spacecraft", "Propagate"] {
        let Ok(page) = library.page(name) else {
            return;
        };
        assert!(!page.title.is_empty(), "{name} has no title");
        assert!(
            page.blocks
                .iter()
                .any(|block| matches!(block, HelpBlock::Heading(_))),
            "{name} has no heading"
        );
        for block in &page.blocks {
            let text = match block {
                HelpBlock::Heading(text)
                | HelpBlock::Paragraph(text)
                | HelpBlock::Code(text)
                | HelpBlock::ListItem(text) => text,
            };
            for leftover in ["&lt;", "&gt;", "&amp;", "&quot;", "&nbsp;"] {
                assert!(!text.contains(leftover), "{name}: {leftover} in {text:?}");
            }
        }
    }
    let code = library.page("Propagate").expect("Propagate page");
    assert!(
        code.blocks
            .iter()
            .any(|block| matches!(block, HelpBlock::Code(text) if text.contains('\n'))),
        "no multi-line code block in Propagate"
    );
}

#[test]
fn an_unclosed_attribute_quote_does_not_swallow_the_page() {
    let fx = Fixture::new("unclosed-quote");
    fx.write(
        "Quote",
        b"<title>Quote</title><p class=\"x>Alpha</p><p>Beta</p>",
    );
    let page = library(&fx).page("Quote").expect("page");
    assert!(
        page.blocks
            .contains(&HelpBlock::Paragraph("Alpha".to_string()))
    );
    assert!(
        page.blocks
            .contains(&HelpBlock::Paragraph("Beta".to_string()))
    );
}

#[test]
fn a_void_element_with_a_nav_class_hides_nothing() {
    let fx = Fixture::new("void-nav");
    fx.write(
        "Void",
        b"<title>Void</title><p>Before</p><hr class=\"navfooter\"><p>After</p>\
          <img class=\"navheader\" src=\"a.png\"><p>Last</p>",
    );
    let page = library(&fx).page("Void").expect("page");
    for text in ["Before", "After", "Last"] {
        assert!(
            page.blocks
                .contains(&HelpBlock::Paragraph(text.to_string())),
            "{text} is missing"
        );
    }
}

#[test]
fn only_the_class_attribute_hides_navigation() {
    let fx = Fixture::new("class-attr");
    fx.write(
        "Attr",
        b"<title>Attr</title><div data-class=\"navheader\"><p>Keep me</p></div>\
          <div class=\"navheaderx\"><p>Keep too</p></div>\
          <div class=\"a navfooter b\"><p>Drop me</p></div>",
    );
    let page = library(&fx).page("Attr").expect("page");
    let has = |text: &str| {
        page.blocks
            .contains(&HelpBlock::Paragraph(text.to_string()))
    };
    assert!(has("Keep me"));
    assert!(has("Keep too"));
    assert!(!has("Drop me"));
}

#[test]
fn a_missing_title_end_does_not_swallow_the_body() {
    let fx = Fixture::new("open-title");
    fx.write(
        "Open",
        b"<html><head><title>Achieve<p>Body</p></head><body></body></html>",
    );
    let page = library(&fx).page("Open").expect("page");
    assert_eq!(page.title, "Achieve");
    assert!(
        page.blocks
            .contains(&HelpBlock::Paragraph("Body".to_string()))
    );
}

#[test]
fn help_search_page_reports_the_full_line_count() {
    let fx = Fixture::new("line-count");
    let html: String = (0..2100).map(|n| format!("<p>line {n}</p>\n")).collect();
    fx.write("Long", html.as_bytes());
    let audit = Arc::new(
        AuditLog::open(fx.root.join("audit.log"), RotationConfig::default()).expect("audit"),
    );
    let workspace = fx.root.join("workspace");
    fs::create_dir_all(&workspace).expect("workspace");
    let session = ActionSession::new(workspace.clone(), Arc::clone(&audit))
        .expect("session")
        .with_engine_paths(fx.root.join("host"), fx.root.clone());

    let output = session
        .run_as_user("help_search", json!({ "query": "", "page": "Long" }))
        .expect("page call");
    let ActionOutput::HelpSearch(output) = output else {
        panic!("expected a help search output");
    };
    let text = output.page.expect("page text");
    assert_eq!(text.line_count, 2100);
    assert!(text.truncated);
    assert_eq!(text.text.lines().count(), 2000);
}
