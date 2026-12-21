"""Unit tests of `affected.py`. Run them with `python3 -m unittest discover -s scripts`."""

import contextlib
import io
import unittest

from affected import (
    ALL,
    Crate,
    clippy_commands,
    crates_from_metadata,
    doc_commands,
    format_selection,
    main,
    parse_selection,
    select,
    test_commands,
)

# The workspace graph: `gold` depends on `storage`, `api` on `storage` and `xbrl`, and `sec` on
# `storage`, `xbrl`, and `state_maschine`.
WORKSPACE = [
    Crate("api", "api", frozenset({"storage", "xbrl"})),
    Crate("gold", "gold", frozenset({"storage"})),
    Crate("sec", "sec", frozenset({"storage", "xbrl", "state_maschine"})),
    Crate("state_maschine", "state_maschine", frozenset()),
    Crate("storage", "storage", frozenset()),
    Crate("xbrl", "xbrl", frozenset()),
]


class SelectTest(unittest.TestCase):
    def test_should_select_api_alone_when_only_api_changes(self):
        changed_files = ["api/src/lib.rs"]

        expected_result = ["api"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_gold_alone_when_only_gold_changes(self):
        changed_files = ["gold/src/lib.rs"]

        expected_result = ["gold"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_sec_alone_when_only_sec_changes(self):
        changed_files = ["sec/src/main.rs"]

        expected_result = ["sec"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_xbrl_and_its_dependents_when_xbrl_changes(self):
        changed_files = ["xbrl/src/lib.rs"]

        expected_result = ["api", "sec", "xbrl"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_storage_and_its_dependents_when_storage_changes(self):
        changed_files = ["storage/src/lib.rs"]

        expected_result = ["api", "gold", "sec", "storage"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_state_maschine_and_sec_when_state_maschine_changes(self):
        changed_files = ["state_maschine/src/lib.rs"]

        expected_result = ["sec", "state_maschine"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_each_changed_crate_when_two_crates_change(self):
        changed_files = ["api/src/lib.rs", "gold/Cargo.toml"]

        expected_result = ["api", "gold"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_the_dependents_of_a_dependent_when_the_chain_is_deeper(self):
        crates = [
            Crate("base", "base", frozenset()),
            Crate("middle", "middle", frozenset({"base"})),
            Crate("top", "top", frozenset({"middle"})),
        ]
        changed_files = ["base/src/lib.rs"]

        expected_result = ["base", "middle", "top"]

        result = select(changed_files, crates)

        self.assertEqual(result, expected_result)

    def test_should_select_the_crate_with_the_longest_folder_when_folders_nest(self):
        crates = [
            Crate("outer", "outer", frozenset()),
            Crate("inner", "outer/inner", frozenset()),
        ]
        changed_files = ["outer/inner/src/lib.rs"]

        expected_result = ["inner"]

        result = select(changed_files, crates)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_a_sibling_folder_shares_the_prefix_of_a_crate(self):
        changed_files = ["api_client/src/lib.rs"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_both_crates_once_when_two_crates_depend_on_each_other(self):
        crates = [
            Crate("first", "first", frozenset({"second"})),
            Crate("second", "second", frozenset({"first"})),
        ]
        changed_files = ["first/src/lib.rs"]

        expected_result = ["first", "second"]

        result = select(changed_files, crates)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_cargo_lock_changes(self):
        changed_files = ["api/src/lib.rs", "Cargo.lock"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_root_manifest_changes(self):
        changed_files = ["Cargo.toml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_toolchain_changes(self):
        changed_files = ["rust-toolchain.toml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_nextest_config_changes(self):
        changed_files = [".config/nextest.toml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_cargo_config_changes(self):
        changed_files = [".cargo/config.toml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_ci_workflow_changes(self):
        changed_files = [".github/workflows/ci.yaml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_the_selection_script_changes(self):
        changed_files = ["scripts/affected.py"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_all_when_a_file_outside_every_crate_changes(self):
        changed_files = ["deploy/workflows/silver-daily.yaml"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_nothing_when_only_markdown_docs_and_claude_files_change(self):
        changed_files = ["README.md", "api/README.md", "docs/adr/0001-mvp-database.md",
                         ".claude/skills/testing/SKILL.md"]

        expected_result = []

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_nothing_when_no_file_changes(self):
        changed_files = []

        expected_result = []

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_ignore_markdown_when_a_crate_also_changes(self):
        changed_files = ["docs/adr/0001-mvp-database.md", "gold/src/lib.rs"]

        expected_result = ["gold"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)


class CratesFromMetadataTest(unittest.TestCase):
    def test_should_read_workspace_dependencies_of_every_kind_without_self_or_registry_crates(self):
        metadata = {
            "workspace_root": "/repo",
            "packages": [
                {
                    "name": "storage",
                    "manifest_path": "/repo/storage/Cargo.toml",
                    "dependencies": [{"name": "serde", "kind": None}],
                },
                {
                    "name": "xbrl",
                    "manifest_path": "/repo/xbrl/Cargo.toml",
                    "dependencies": [{"name": "xbrl", "kind": "dev", "path": "/repo/xbrl"}],
                },
                {
                    "name": "api",
                    "manifest_path": "/repo/api/Cargo.toml",
                    "dependencies": [
                        {"name": "storage", "kind": None, "path": "/repo/storage"},
                        {"name": "xbrl", "kind": "dev", "path": "/repo/xbrl"},
                    ],
                },
            ],
        }

        expected_result = [
            Crate("storage", "storage", frozenset()),
            Crate("xbrl", "xbrl", frozenset()),
            Crate("api", "api", frozenset({"storage", "xbrl"})),
        ]

        result = crates_from_metadata(metadata)

        self.assertEqual(result, expected_result)


class SelectionTextTest(unittest.TestCase):
    def test_should_write_crate_names_separated_by_spaces_for_a_list(self):
        selection = ["api", "gold"]

        expected_result = "api gold"

        result = format_selection(selection)

        self.assertEqual(result, expected_result)

    def test_should_write_an_empty_line_for_an_empty_selection(self):
        selection = []

        expected_result = ""

        result = format_selection(selection)

        self.assertEqual(result, expected_result)

    def test_should_read_back_the_list_that_format_selection_wrote(self):
        text = "api gold\n"

        expected_result = ["api", "gold"]

        result = parse_selection(text)

        self.assertEqual(result, expected_result)

    def test_should_read_all_when_the_text_is_all(self):
        text = "all"

        expected_result = ALL

        result = parse_selection(text)

        self.assertEqual(result, expected_result)


class CommandsTest(unittest.TestCase):
    def test_should_build_the_whole_workspace_when_the_selection_is_all(self):
        selection = ALL

        expected_result = [
            ["cargo", "nextest", "run", "--workspace", "--all-features", "--profile", "ci"],
            ["cargo", "test", "--doc", "--workspace", "--all-features"],
        ]

        result = test_commands(selection, "ci")

        self.assertEqual(result, expected_result)

    def test_should_pass_a_package_flag_per_crate_and_no_profile_for_the_default_profile(self):
        selection = ["api", "sec"]

        expected_result = [
            ["cargo", "nextest", "run", "-p", "api", "-p", "sec", "--all-features"],
            ["cargo", "test", "--doc", "-p", "api", "-p", "sec", "--all-features"],
        ]

        result = test_commands(selection, "default")

        self.assertEqual(result, expected_result)

    def test_should_run_clippy_on_every_target_of_the_selected_crates(self):
        selection = ["gold"]

        expected_result = [
            ["cargo", "clippy", "-p", "gold", "--all-targets", "--all-features", "--", "-D",
             "warnings"],
        ]

        result = clippy_commands(selection)

        self.assertEqual(result, expected_result)

    def test_should_build_the_documentation_of_the_selected_crates(self):
        selection = ["xbrl"]

        expected_result = [
            ["cargo", "doc", "--no-deps", "--document-private-items", "-p", "xbrl",
             "--all-features"],
        ]

        result = doc_commands(selection)

        self.assertEqual(result, expected_result)


class MainTest(unittest.TestCase):
    def test_should_fail_with_a_usage_error_when_crates_is_empty(self):
        arguments = ["test", "--crates", ""]

        expected_result = 2

        try:
            with contextlib.redirect_stderr(io.StringIO()):
                main(arguments)
            result = 0
        except SystemExit as error:
            result = error.code

        self.assertEqual(result, expected_result)


if __name__ == "__main__":
    unittest.main()
