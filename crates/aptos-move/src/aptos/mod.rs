//! Aptos Move test scaffolding.
//!
//! Turns a `.tree` spec into a `#[test_only]` Move module that holds one
//! `#[test]` function per branch of the tree.

use std::{collections::HashSet, fmt::Write};

use anyhow::{bail, Result};
use bulloak_syntax::{parse, Action, Ast, Condition};

/// The address used for the generated module when none is configured.
pub const DEFAULT_MODULE_ADDRESS: &str = "0x1337";

/// Action prefixes that mark a test as expected to abort.
const ABORT_KEYWORDS: &[&str] =
    &["it should abort", "it should revert", "it should panic"];

/// Indentation for one level inside the generated module.
const INDENT: &str = "    ";

/// Settings for the Aptos Move scaffold.
#[derive(Debug, Clone)]
pub struct MoveConfig {
    /// The address the generated test module is published under, for example
    /// `0x1337` or a named address such as `my_app`.
    pub address: String,
}

impl Default for MoveConfig {
    fn default() -> Self {
        Self { address: DEFAULT_MODULE_ADDRESS.to_owned() }
    }
}

/// One `#[test]` function in the generated module.
struct TestFn {
    name: String,
    expects_abort: bool,
    comments: Vec<String>,
}

/// Generates an Aptos Move test module from the text of a `.tree` file.
///
/// # Errors
///
/// Returns an error if the tree does not parse, if it has more than one root,
/// or if two branches would produce a test function with the same name.
pub fn scaffold(text: &str, cfg: &MoveConfig) -> Result<String> {
    let forest = parse(text)?;
    let [Ast::Root(root)] = forest.as_slice() else {
        bail!(
            "the Aptos Move backend supports one root per .tree file for now, found {}",
            forest.len()
        );
    };

    let mut tests = Vec::new();
    let root_actions: Vec<&Action> = actions_of(&root.children).collect();
    for action in &root_actions {
        tests.push(TestFn {
            name: format!("test_{}", to_snake_case(&strip_it(&action.title))),
            expects_abort: expects_abort(action),
            comments: action_comments(action),
        });
    }
    for condition in conditions_of(&root.children) {
        collect_tests(condition, &mut tests);
    }

    let mut seen = HashSet::new();
    for test in &tests {
        if !seen.insert(test.name.as_str()) {
            bail!(
                "two branches produce the same test name `{}`; give one of them a different title",
                test.name
            );
        }
    }

    let module_name = format!("{}_tests", to_snake_case(&root.contract_name));
    Ok(emit(&cfg.address, &module_name, &tests))
}

/// Adds a test for `condition` if it has actions, then walks its child
/// conditions.
fn collect_tests(condition: &Condition, tests: &mut Vec<TestFn>) {
    let actions: Vec<&Action> = actions_of(&condition.children).collect();
    if !actions.is_empty() {
        tests.push(TestFn {
            name: format!("test_{}", to_snake_case(&condition.title)),
            expects_abort: actions.iter().any(|a| expects_abort(a)),
            comments: actions.iter().flat_map(|a| action_comments(a)).collect(),
        });
    }
    for child in conditions_of(&condition.children) {
        collect_tests(child, tests);
    }
}

fn actions_of(children: &[Ast]) -> impl Iterator<Item = &Action> {
    children.iter().filter_map(|c| match c {
        Ast::Action(a) => Some(a),
        _ => None,
    })
}

fn conditions_of(children: &[Ast]) -> impl Iterator<Item = &Condition> {
    children.iter().filter_map(|c| match c {
        Ast::Condition(c) => Some(c),
        _ => None,
    })
}

fn expects_abort(action: &Action) -> bool {
    let title = action.title.to_lowercase();
    ABORT_KEYWORDS.iter().any(|k| title.starts_with(k))
}

/// The action title, followed by any description lines under it.
fn action_comments(action: &Action) -> Vec<String> {
    let mut lines = vec![action.title.clone()];
    lines.extend(action.children.iter().filter_map(|c| match c {
        Ast::ActionDescription(d) => Some(d.text.trim().to_owned()),
        _ => None,
    }));
    lines
}

/// Removes a leading "it " so `it should work` becomes `should work`.
fn strip_it(title: &str) -> String {
    let lower = title.to_lowercase();
    match lower.strip_prefix("it ") {
        Some(_) => title[3..].to_owned(),
        None => title.to_owned(),
    }
}

/// Turns a title such as `When the vault is empty.` into
/// `when_the_vault_is_empty`.
fn to_snake_case(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_lower = false;
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && prev_lower {
                out.push('_');
            }
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
            out.push(c.to_ascii_lowercase());
        } else {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            prev_lower = false;
        }
    }
    out.trim_end_matches('_').to_owned()
}

fn emit(address: &str, module_name: &str, tests: &[TestFn]) -> String {
    let mut out = String::from("// Generated by bulloak\n\n#[test_only]\n");
    // Writing to a `String` cannot fail, so the results are ignored.
    let _ = writeln!(out, "module {address}::{module_name} {{");
    for (i, test) in tests.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let _ = writeln!(out, "{INDENT}#[test]");
        if test.expects_abort {
            let _ = writeln!(out, "{INDENT}#[expected_failure]");
        }
        let _ = writeln!(out, "{INDENT}fun {}() {{", test.name);
        for line in &test.comments {
            let _ = writeln!(out, "{INDENT}{INDENT}// {line}");
        }
        let _ = writeln!(out, "{INDENT}}}");
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn run(tree: &str) -> Result<String> {
        scaffold(tree.trim(), &MoveConfig::default())
    }

    #[test]
    fn single_leaf() {
        let out = run(r"
Vault
└── When deposit is positive
    └── It should increase the balance.
")
        .unwrap();
        assert_eq!(
            out,
            "// Generated by bulloak

#[test_only]
module 0x1337::vault_tests {
    #[test]
    fun test_when_deposit_is_positive() {
        // It should increase the balance.
    }
}
"
        );
    }

    #[test]
    fn root_actions_and_nested_conditions() {
        let out = run(r"
hash_pair
├── It should never abort.
└── Given the pair is sorted
    ├── It should hash in order.
    └── When the first item is zero
        └── It should abort with E_ZERO.
            └── The error code is 1.
")
        .unwrap();
        assert_eq!(
            out,
            "// Generated by bulloak

#[test_only]
module 0x1337::hash_pair_tests {
    #[test]
    fun test_should_never_abort() {
        // It should never abort.
    }

    #[test]
    fun test_given_the_pair_is_sorted() {
        // It should hash in order.
    }

    #[test]
    #[expected_failure]
    fun test_when_the_first_item_is_zero() {
        // It should abort with E_ZERO.
        // The error code is 1.
    }
}
"
        );
    }

    #[test]
    fn revert_and_panic_also_expect_failure() {
        for verb in ["revert", "panic"] {
            let out = run(&format!(
                "divide\n└── When divisor is zero\n    └── It should {verb}."
            ))
            .unwrap();
            assert!(out.contains("#[expected_failure]"), "{verb}: {out}");
        }
    }

    #[test]
    fn uses_configured_address() {
        let cfg = MoveConfig { address: "my_app".to_owned() };
        let out = scaffold("Vault\n└── It should work.", &cfg).unwrap();
        assert!(out.contains("module my_app::vault_tests {"));
    }

    #[test]
    fn camel_case_root_becomes_snake_case() {
        let out = run("TokenVault\n└── It should work.").unwrap();
        assert!(out.contains("module 0x1337::token_vault_tests {"));
    }

    #[test]
    fn rejects_duplicate_test_names() {
        let err = run(r"
Vault
├── When empty
│   └── Given owner
│       └── It should work.
└── When full
    └── Given owner
        └── It should work.
")
        .unwrap_err();
        assert!(err.to_string().contains("same test name `test_given_owner`"));
    }

    #[test]
    fn rejects_multiple_roots() {
        let err = run(
            "Vault::deposit\n└── It should work.\n\nVault::withdraw\n└── It should work.",
        )
        .unwrap_err();
        assert!(err.to_string().contains("one root per .tree file"));
    }
}
