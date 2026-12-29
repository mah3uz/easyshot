use super::*;
use crate::agent::skill::tests::words;
use crate::agent::skill_install::FILES;
use es_studio::ops::Op;

const DOC: &str =
    include_str!("../../../../../../assets/agent-skill/easyshot/references/studio.md");

/// The fenced lines after an opening fence of `language`, one string for each block.
fn blocks(language: &str) -> Vec<String> {
    let (mut found, mut open) = (Vec::new(), None::<(String, String)>);
    for line in DOC.lines() {
        match (line.strip_prefix("```"), &mut open) {
            (Some(named), None) => open = Some((named.to_owned(), String::new())),
            (Some(_), Some(_)) => found.extend(open.take()),
            (None, Some((_, text))) => *text += &format!("{line}\n"),
            (None, None) => {}
        }
    }
    let wanted = found.into_iter().filter(|(named, _)| named == language);
    wanted.map(|(_, text)| text).collect()
}

fn verbs() -> Vec<String> {
    let cli = Cli::command();
    let agent = cli.find_subcommand("agent").unwrap();
    let studio = agent.find_subcommand("studio").unwrap();
    let names = studio.get_subcommands().map(|c| c.get_name().to_owned());
    names.collect()
}

/// What stands between backticks outside the fenced blocks.
fn spans(line: &str) -> impl Iterator<Item = &str> {
    line.split('`').skip(1).step_by(2)
}

#[test]
fn every_command_in_the_studio_reference_parses_with_the_real_cli() {
    let text = blocks("").concat();
    let commands: Vec<&str> = text.lines().collect();
    assert!(commands.len() >= 25, "found {}", commands.len());
    for line in commands {
        assert!(line.starts_with("easyshot agent studio "), "{line}");
        let argv = words(line);
        let cli = Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("{line}: {e}"));
        cli.request().unwrap_or_else(|e| panic!("{line}: {e}"));
    }
}

#[test]
fn every_batch_in_the_studio_reference_applies() {
    let f = Fixture::lasting(60);
    image::RgbImage::new(40, 10)
        .save(f.dir.join("logo.png"))
        .unwrap();
    fs::write(f.dir.join("music.ogg"), "x").unwrap();
    let batches = blocks("json");
    assert!(batches.len() >= 5, "found {}", batches.len());
    for text in batches {
        let ops = f.file("ops.json", &text);
        let (code, reply) = f.run(StudioVerb::Apply {
            project: f.dir.clone(),
            ops,
            dry_run: true,
            base_rev: None,
        });
        assert_eq!(code, 0, "{text}{reply}");
        assert_eq!(reply["warnings"], json!([]), "{text}");
    }
}

#[test]
fn every_verb_and_op_the_studio_reference_names_exists() {
    let verbs = verbs();
    let is_known = |name: &str| Op::NAMES.contains(&name) || verbs.iter().any(|v| v == name);
    let rows = DOC.lines().filter_map(|l| l.strip_prefix("| "));
    let table: Vec<&str> = rows
        .skip_while(|row| !row.starts_with("Asked |"))
        .filter_map(|row| row.split_once(" | "))
        .flat_map(|(_, names)| spans(names))
        .collect();
    assert!(table.len() >= 20, "{table:?}");
    for name in table {
        assert!(is_known(name), "{name}");
    }
    let ends = [
        "_add", "_set", "_remove", "_move", "_trim", "_split", "_enable", "_style",
    ];
    for name in DOC.lines().flat_map(spans) {
        let is_word = |c: char| c.is_ascii_lowercase() || c == '_' || c == '-';
        let hyphened = name.contains('-') && !name.starts_with('-') && !name.ends_with('-');
        if name.chars().all(is_word) && (hyphened || ends.iter().any(|e| name.ends_with(e))) {
            assert!(is_known(name), "{name}");
        }
    }
}

#[test]
fn the_skill_neither_installs_nor_links_the_studio_reference() {
    let installed: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
    assert_eq!(installed, ["SKILL.md", "references/commands.md"]);
    for (name, text) in FILES {
        assert!(!text.contains("studio"), "{name}");
    }
}
