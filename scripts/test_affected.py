"""Unit tests of `affected.py`. Run them with `python3 -m unittest discover -s scripts`."""

import contextlib
import io
import unittest

from affected import (
    ALL,
    Crate,
    base_images,
    binary_packages,
    clippy_commands,
    crates_from_metadata,
    doc_commands,
    format_selection,
    image_binaries,
    image_input_files,
    image_key,
    main,
    parse_ls_tree,
    parse_selection,
    select,
    test_commands,
    with_dependencies,
)

# The workspace graph: `api` and `gold` depend on `storage` and `xbrl`, and `sec` on `storage`,
# `xbrl`, and `state_maschine`.
WORKSPACE = [
    Crate("api", "api", frozenset({"storage", "xbrl"})),
    Crate("gold", "gold", frozenset({"storage", "xbrl"})),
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

    def test_should_select_every_crate_when_a_fixture_of_gold_changes(self):
        changed_files = ["gold/fixtures/companies.json"]

        expected_result = ALL

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_sec_alone_when_only_sec_changes(self):
        changed_files = ["sec/src/main.rs"]

        expected_result = ["sec"]

        result = select(changed_files, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_select_xbrl_and_its_dependents_when_xbrl_changes(self):
        changed_files = ["xbrl/src/lib.rs"]

        expected_result = ["api", "gold", "sec", "xbrl"]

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

    def test_should_select_the_dependent_when_a_dev_dependency_changes(self):
        crates = [
            Crate("gold", "gold", frozenset(), frozenset({"xbrl"})),
            Crate("xbrl", "xbrl", frozenset()),
        ]
        changed_files = ["xbrl/src/lib.rs"]

        expected_result = ["gold", "xbrl"]

        result = select(changed_files, crates)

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
    def test_should_split_dev_dependencies_from_the_others_without_self_or_registry_crates(self):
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
                        {"name": "storage", "kind": "build", "path": "/repo/storage"},
                        {"name": "xbrl", "kind": "dev", "path": "/repo/xbrl"},
                    ],
                },
            ],
        }

        expected_result = [
            Crate("storage", "storage", frozenset()),
            Crate("xbrl", "xbrl", frozenset()),
            Crate("api", "api", frozenset({"storage"}), frozenset({"xbrl"})),
        ]

        result = crates_from_metadata(metadata)

        self.assertEqual(result, expected_result)

    def test_should_keep_a_crate_in_both_sets_when_it_is_a_normal_and_a_dev_dependency(self):
        metadata = {
            "workspace_root": "/repo",
            "packages": [
                {"name": "xbrl", "manifest_path": "/repo/xbrl/Cargo.toml", "dependencies": []},
                {
                    "name": "sec",
                    "manifest_path": "/repo/sec/Cargo.toml",
                    "dependencies": [
                        {"name": "xbrl", "kind": None, "path": "/repo/xbrl"},
                        {"name": "xbrl", "kind": "dev", "path": "/repo/xbrl"},
                    ],
                },
            ],
        }

        expected_result = [
            Crate("xbrl", "xbrl", frozenset()),
            Crate("sec", "sec", frozenset({"xbrl"}), frozenset({"xbrl"})),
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


class WithDependenciesTest(unittest.TestCase):
    def test_should_return_each_dependency_at_any_depth_for_sec(self):
        names = {"sec"}

        expected_result = {"sec", "state_maschine", "storage", "xbrl"}

        result = with_dependencies(names, WORKSPACE)

        self.assertEqual(result, expected_result)

    def test_should_leave_out_a_dev_dependency_when_a_dependency_has_it(self):
        names = {"gold"}
        crates = [
            Crate("gold", "gold", frozenset({"storage"})),
            Crate("storage", "storage", frozenset(), frozenset({"xbrl"})),
            Crate("xbrl", "xbrl", frozenset()),
        ]

        expected_result = {"gold", "storage"}

        result = with_dependencies(names, crates)

        self.assertEqual(result, expected_result)

    def test_should_return_the_crate_alone_when_it_has_no_dependency(self):
        names = {"storage"}

        expected_result = {"storage"}

        result = with_dependencies(names, WORKSPACE)

        self.assertEqual(result, expected_result)


class ImageBinariesTest(unittest.TestCase):
    def test_should_pair_each_image_stage_with_the_binary_it_copies(self):
        dockerfile = (
            "FROM --platform=linux/amd64 rust:1 AS build\n"
            "COPY . .\n"
            "FROM distroless AS runtime\n"
            "COPY --from=build /out/etc/passwd /etc/\n"
            "FROM runtime AS daily-filings\n"
            "COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/daily_filings "
            "/usr/local/bin/daily_filings\n"
            "FROM runtime AS gold-export\n"
            "COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/gold-export "
            "/usr/local/bin/gold-export\n"
        )

        expected_result = [("daily-filings", "daily_filings"), ("gold-export", "gold-export")]

        result = image_binaries(dockerfile)

        self.assertEqual(result, expected_result)

    def test_should_fail_when_no_stage_copies_a_binary(self):
        dockerfile = "FROM rust:1 AS build\nRUN cargo build\n"

        with self.assertRaises(ValueError):
            image_binaries(dockerfile)


class BinaryPackagesTest(unittest.TestCase):
    def test_should_map_each_binary_to_its_package_and_skip_libraries(self):
        metadata = {
            "packages": [
                {"name": "gold", "targets": [
                    {"name": "gold", "kind": ["lib"]},
                    {"name": "gold-export", "kind": ["bin"]},
                ]},
                {"name": "sec", "targets": [
                    {"name": "build-script-build", "kind": ["custom-build"]},
                    {"name": "transform", "kind": ["bin"]},
                ]},
            ],
        }

        expected_result = {"gold-export": "gold", "transform": "sec"}

        result = binary_packages(metadata)

        self.assertEqual(result, expected_result)


class BaseImagesTest(unittest.TestCase):
    def test_should_list_each_pulled_image_once_and_skip_the_stages(self):
        dockerfile = (
            "FROM --platform=linux/amd64 gcr.io/distroless/static-debian13 AS distroless\n"
            "FROM --platform=linux/amd64 rust:1.99.1-trixie AS build\n"
            "FROM distroless AS runtime\n"
            "FROM runtime AS backfill\n"
            "FROM rust:1.99.1-trixie\n"
        )

        expected_result = ["gcr.io/distroless/static-debian13", "rust:1.99.1-trixie"]

        result = base_images(dockerfile)

        self.assertEqual(result, expected_result)


# One file per kind of path that the key of an image keeps or drops.
FILES = [
    ("Cargo.lock", "o1"),
    (".cargo/config.toml", "o2"),
    (".cargo-x/a", "o19"),
    ("Dockerfile", "o20"),
    ("README.md", "o3"),
    ("api/Cargo.toml", "o4"),
    ("api/src/lib.rs", "o5"),
    ("deploy/workflows/silver-daily.yaml", "o6"),
    ("gold/Cargo.toml", "o7"),
    ("gold/contract/company.schema.json", "o8"),
    ("gold/design/export.md", "o9"),
    ("gold/src/lib.rs", "o10"),
    ("gold/src/notes.md", "o21"),
    ("gold/tests/it/main.rs", "o11"),
    ("golden/x.rs", "o22"),
    ("sec/Cargo.toml", "o12"),
    ("sec/src/lib/lib.rs", "o13"),
    ("sec/src/tests/fixture.rs", "o14"),
    ("storage/benches/write.rs", "o15"),
    ("storage/src/lib.rs", "o16"),
    ("xbrl/Cargo.toml", "o17"),
    ("xbrl/src/lib.rs", "o18"),
]


class ImageInputFilesTest(unittest.TestCase):
    def test_should_keep_the_sources_of_gold_and_its_dependencies_for_gold(self):
        package = "gold"

        expected_result = [
            (".cargo/config.toml", "o2"),
            ("Cargo.lock", "o1"),
            ("Dockerfile", "o20"),
            ("api/Cargo.toml", "o4"),
            ("gold/Cargo.toml", "o7"),
            ("gold/contract/company.schema.json", "o8"),
            ("gold/src/lib.rs", "o10"),
            ("sec/Cargo.toml", "o12"),
            ("storage/src/lib.rs", "o16"),
            ("xbrl/Cargo.toml", "o17"),
            ("xbrl/src/lib.rs", "o18"),
        ]

        result = image_input_files(package, WORKSPACE, FILES)

        self.assertEqual(result, expected_result)

    def test_should_keep_the_sources_of_sec_and_its_dependencies_for_sec(self):
        package = "sec"

        expected_result = [
            (".cargo/config.toml", "o2"),
            ("Cargo.lock", "o1"),
            ("Dockerfile", "o20"),
            ("api/Cargo.toml", "o4"),
            ("gold/Cargo.toml", "o7"),
            ("sec/Cargo.toml", "o12"),
            ("sec/src/lib/lib.rs", "o13"),
            ("sec/src/tests/fixture.rs", "o14"),
            ("storage/src/lib.rs", "o16"),
            ("xbrl/Cargo.toml", "o17"),
            ("xbrl/src/lib.rs", "o18"),
        ]

        result = image_input_files(package, WORKSPACE, FILES)

        self.assertEqual(result, expected_result)

    def test_should_leave_out_the_sources_of_a_dev_dependency_and_keep_its_manifest(self):
        package = "gold"
        crates = [
            Crate("gold", "gold", frozenset(), frozenset({"xbrl"})),
            Crate("xbrl", "xbrl", frozenset()),
        ]
        files = [
            ("gold/src/lib.rs", "o1"),
            ("xbrl/Cargo.toml", "o2"),
            ("xbrl/src/lib.rs", "o3"),
        ]

        expected_result = [("gold/src/lib.rs", "o1"), ("xbrl/Cargo.toml", "o2")]

        result = image_input_files(package, crates, files)

        self.assertEqual(result, expected_result)


class ParseLsTreeTest(unittest.TestCase):
    def test_should_keep_a_path_with_a_tab_and_bytes_outside_ascii(self):
        output = (
            "100644 blob aaa\tsec/src/\u00fc.rs\0"
            "100644 blob bbb\tsec/src/a\tb.rs\0"
        )

        expected_result = [("sec/src/\u00fc.rs", "aaa"), ("sec/src/a\tb.rs", "bbb")]

        result = parse_ls_tree(output)

        self.assertEqual(result, expected_result)


class ImageKeyTest(unittest.TestCase):
    def test_should_hash_one_line_per_path_and_object_id_and_per_base_image(self):
        objects = [("Cargo.lock", "aaa"), ("sec", "bbb")]
        bases = [("rust:1", "sha256:ccc")]

        expected_result = "7fe65fe411c19f29acafacca86c21332595600db203450181beaea9d140437e4"

        result = image_key(objects, bases)

        self.assertEqual(result, expected_result)

    def test_should_change_the_key_when_a_base_image_moves(self):
        objects = [("Cargo.lock", "aaa"), ("sec", "bbb")]
        bases = [("rust:1", "sha256:ddd")]

        expected_result = "5423917e0e0154b8e82810abcb83fe451b0fb2540678300085596531e8e97a70"

        result = image_key(objects, bases)

        self.assertEqual(result, expected_result)

    def test_should_change_the_key_when_one_object_id_changes(self):
        objects = [("Cargo.lock", "aaa"), ("sec", "eee")]
        bases = [("rust:1", "sha256:ccc")]

        expected_result = "4991f079c185f2de98212b9f5b9ac2d2de372051858564d32918cbe61d9cbf03"

        result = image_key(objects, bases)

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
