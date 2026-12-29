import json
import os
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from threading import Thread

import pytest
from helpers import RattlerBuild, get_extracted_package, get_package


def _write_test_channel(
    channel: Path, packages: dict[str, list[str]], base_url: str | None = None
):
    noarch = channel / "noarch"
    noarch.mkdir(parents=True)
    info = {"subdir": "noarch"}
    if base_url is not None:
        info["base_url"] = base_url
    records = {
        f"{name}-2.0-0.tar.bz2": {
            "name": name,
            "version": "2.0",
            "build": "0",
            "build_number": 0,
            "depends": depends,
            "subdir": "noarch",
            "noarch": "generic",
        }
        for name, depends in packages.items()
    }
    (noarch / "repodata.json").write_text(
        json.dumps({"info": info, "packages": records})
    )


def test_render_only(rattler_build: RattlerBuild, tmp_path: Path):
    tests = tmp_path / "info" / "tests"
    tests.mkdir(parents=True)
    (tests / "tests.yaml").write_text("- script: echo first\n- script: echo second\n")

    output = rattler_build(
        "test", "-p", str(tmp_path), "--render-only", "--test-index", "1"
    )
    assert json.loads(output) == [{"script": "echo second"}]


@pytest.mark.skipif(os.name == "nt", reason="creating symlinks can require privileges")
def test_render_only_archive_symlink(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path
):
    rattler_build.build(
        recipes / "test-execution/recipe-test-succeed.yaml",
        tmp_path,
        extra_args=["--test=skip"],
    )
    package = get_package(tmp_path, "test-execution")
    alias = tmp_path / "latest"
    alias.symlink_to(package)
    assert rattler_build("test", "-p", str(alias), "--render-only") == rattler_build(
        "test", "-p", str(package), "--render-only"
    )


def test_render_only_with_solve(rattler_build: RattlerBuild, tmp_path: Path):
    recipe = tmp_path / "recipe.yaml"
    recipe.write_text(
        """\
package:
  name: preview-test
  version: "1.0"
tests:
  - script: exit 1
    requirements:
      run: [preview-dependency]
"""
    )
    rattler_build.build(recipe, tmp_path / "build", extra_args=["--test=skip"])
    package = get_package(tmp_path / "build", "preview-test")

    # The channel contains no archives. Installation would fail.
    channel = tmp_path / "channel"
    _write_test_channel(
        channel, {"preview-dependency": ["preview-runtime"], "preview-runtime": []}
    )
    output = rattler_build(
        "test",
        "-p",
        str(package),
        "--render-only",
        "--with-solve",
        "-c",
        channel.as_uri(),
    )
    (environment,) = json.loads(output)
    assert {(pkg["name"], pkg["version"]) for pkg in environment["packages"]} == {
        ("preview-test", "1.0"),
        ("preview-dependency", "2.0"),
        ("preview-runtime", "2.0"),
    }


def test_render_only_missing_downstream_package(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path
):
    build_dir = tmp_path / "build"
    rattler_build.build(
        recipes / "downstream_test/fail.yaml", build_dir, extra_args=["--test=skip"]
    )
    package = get_package(build_dir, "upstream-fail")

    class MissingPackage(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_error(404)

    with HTTPServer(("127.0.0.1", 0), MissingPackage) as server:
        channel = tmp_path / "channel"
        _write_test_channel(
            channel,
            {"downstream-fail": []},
            f"http://127.0.0.1:{server.server_port}/noarch/",
        )
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            result = rattler_build(
                "test",
                "-p",
                str(package),
                "--render-only",
                "--with-solve",
                "-c",
                channel.as_uri(),
                capture_output=True,
                encoding="utf-8",
            )
        finally:
            server.shutdown()
            thread.join()

    assert result.returncode == 1
    assert (
        "failed to fetch downstream package downstream-fail-2.0-0.tar.bz2"
        in result.stderr
    )
    assert "404 Not Found" in result.stderr


def test_render_only_legacy(rattler_build: RattlerBuild, tmp_path: Path):
    test_dir = tmp_path / "info" / "test"
    test_dir.mkdir(parents=True)
    (test_dir / "run_test.py").write_bytes(b'print("legacy test")\n')
    (test_dir / "test_time_dependencies.json").write_text('["python"]')

    output = rattler_build("test", "-p", str(tmp_path), "--render-only")
    assert json.loads(output) == [
        {
            "script": {"interpreter": "python", "content": 'print("legacy test")\n'},
            "requirements": {"run": ["python"]},
        }
    ]


@pytest.mark.skipif(
    os.name == "nt", reason="recipe does not support execution on windows"
)
def test_perl_tests(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path, snapshot
):
    rattler_build.build(recipes / "perl-test", tmp_path)
    pkg = get_extracted_package(tmp_path, "perl-call-context")

    assert (pkg / "info" / "tests" / "tests.yaml").exists()
    content = (pkg / "info" / "tests" / "tests.yaml").read_text()

    assert snapshot == content


def test_source_files_copied_to_test(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path
):
    """Test that files.source: ['./'] copies all source files to the test directory (issue #2085)."""
    rattler_build.build(recipes / "test-source-files", tmp_path)
    pkg = get_extracted_package(tmp_path, "test-source-files")

    # Verify the test files were packaged
    assert (
        pkg / "etc" / "conda" / "test-files" / "test-source-files" / "0" / "data.txt"
    ).exists()


@pytest.mark.skipif(os.name == "nt", reason="recipe uses build.sh (unix only)")
def test_conditional_script_empty(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path, snapshot
):
    """Test that a conditional test script evaluating to empty does not fall back to build.sh."""
    rattler_build.build(
        recipes / "test-conditional-script-empty",
        tmp_path,
        extra_args=["--test=skip"],
    )
    pkg = get_extracted_package(tmp_path, "test-conditional-script-empty")

    assert (pkg / "info" / "tests" / "tests.yaml").exists()
    content = (pkg / "info" / "tests" / "tests.yaml").read_text()

    # The test script must not contain the build script content
    assert "Hello" not in content
    assert snapshot == content


def test_env_vars_in_test_scripts(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path
):
    """Test that variant env vars, platform vars, CONDA_BUILD, and SRC_DIR are set in test scripts (issues #1317, #2793)."""
    rattler_build.build(recipes / "test-env-vars-in-tests", tmp_path)


@pytest.mark.skipif(
    os.name != "nt", reason="recipe does not support execution on windows"
)
def test_win_errorlevel_injection(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path, snapshot
):
    rattler_build.build(
        recipes / "test-errorlevel-injection", tmp_path, extra_args=["--test=skip"]
    )
    pkg = get_extracted_package(tmp_path, "test-errorlevel-injection")

    assert (pkg / "info" / "tests" / "tests.yaml").exists()
    content = (pkg / "info" / "tests" / "tests.yaml").read_text()

    assert snapshot == content


@pytest.mark.skipif(os.name == "nt", reason="recipe uses unix commands")
def test_noarch_variant_test_skip(
    rattler_build: RattlerBuild, recipes: Path, tmp_path: Path
):
    """Test that noarch packages with platform-conditional tests don't fail.

    When a noarch package has variants (e.g., build_win: [true, false]) that add
    platform-specific virtual package dependencies (__win / __unix), the test for
    the variant whose virtual package is unavailable on the build platform must
    not attempt to create a test environment.

    Regression test for https://github.com/prefix-dev/rattler-build/issues/2388
    """
    rattler_build.build(recipes / "noarch-test-skip", tmp_path)
