#!/usr/bin/env python3
"""Checks, tests, builds and runs the Android app, within the machine's build limits.

The environment carries what is machine-specific: `ANDROID_NDK_HOME` or `ANDROID_HOME`, an
optional `CARGO_TARGET_DIR`, and `SONORA_BUILD_LOCK`, a lock file every cargo command on the
machine takes one at a time.
"""

import argparse
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ANDROID = ROOT / "android"
MIN_SDK = 29
TARGETS = {
    "aarch64-linux-android": "arm64-v8a",
    "x86_64-linux-android": "x86_64",
}
ACTIVITY = "app.sonora/app.sonora.host.SonoraActivity"
APK = ANDROID / "app/build/outputs/apk/debug/app-debug.apk"
LIBRARY = "sonora"


def sdk() -> Path:
    for name in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        if os.environ.get(name):
            return Path(os.environ[name])
    return Path.home() / "Android/Sdk"


def newest(folder: Path) -> Path:
    """The highest version folder inside `folder`."""
    found = sorted(
        (path for path in folder.glob("*") if path.is_dir()),
        key=lambda path: [int(part) if part.isdigit() else 0 for part in path.name.split(".")],
    )
    if not found:
        sys.exit(f"nothing installed in {folder}")
    return found[-1]


def toolchain_env(targets: list[str]) -> dict[str, str]:
    """The environment cargo needs for the NDK."""
    env = dict(os.environ)
    ndk = Path(env["ANDROID_NDK_HOME"]) if env.get("ANDROID_NDK_HOME") else newest(sdk() / "ndk")
    system = {"Linux": "linux-x86_64", "Darwin": "darwin-x86_64"}.get(platform.system())
    if system is None:
        sys.exit(f"no NDK host for {platform.system()}")
    host = ndk / "toolchains/llvm/prebuilt" / system
    cmake = newest(sdk() / "cmake") / "bin"
    # bindgen, for the crates that generate bindings against the NDK instead of shipping them.
    # The NDK's `limits.h` includes the next one on the search path, so the host's headers must
    # stay off it: `-nostdinc` with the NDK's own folders alone.
    clang = newest(host / "lib/clang") / "include"

    env.update(
        ANDROID_NDK_HOME=str(ndk),
        ANDROID_NDK_ROOT=str(ndk),
        ANDROID_NDK=str(ndk),
        PATH=f"{cmake}{os.pathsep}{host / 'bin'}{os.pathsep}{env['PATH']}",
        LIBCLANG_PATH=str(host / "lib"),
        # Build scripts run on the host, where a linker flag for a linker that is not installed
        # would fail them.
        RUSTFLAGS="",
        RUSTC_WRAPPER="",
    )
    for target in targets:
        lower = target.replace("-", "_")
        upper = lower.upper()
        compiler = host / "bin" / f"{target}{MIN_SDK}-clang"
        env.update(
            {
                f"CC_{lower}": str(compiler),
                f"CXX_{lower}": f"{compiler}++",
                f"AR_{lower}": str(host / "bin/llvm-ar"),
                f"RANLIB_{lower}": str(host / "bin/llvm-ranlib"),
                f"CARGO_TARGET_{upper}_LINKER": str(compiler),
                f"BINDGEN_EXTRA_CLANG_ARGS_{lower}": (
                    f"-nostdinc --target={target}{MIN_SDK} -isystem {clang} "
                    f"-isystem {host / 'sysroot/usr/include' / target} "
                    f"-isystem {host / 'sysroot/usr/include'}"
                ),
            }
        )
    return env


def run(command: list[str], env: dict[str, str] | None = None, cwd: Path = ROOT) -> None:
    print("+", " ".join(command), flush=True)
    code = subprocess.run(command, env=env, cwd=cwd).returncode
    if code:
        sys.exit(code)


def cargo(*args: str) -> list[str]:
    """A cargo command, taking the machine's build lock when one is named."""
    command = ["cargo", *args, "--locked"]
    if os.environ.get("SONORA_BUILD_LOCK"):
        command = [
            "flock",
            "-w",
            "900",
            os.environ["SONORA_BUILD_LOCK"],
            "timeout",
            "3000",
            "ionice",
            "-c",
            "3",
            "nice",
            "-n",
            "10",
            *command,
        ]
    return command


def chosen(args: argparse.Namespace) -> list[str]:
    return [args.target] if args.target else list(TARGETS)


def check(args: argparse.Namespace) -> None:
    targets = chosen(args)
    env = toolchain_env(targets)
    packages = [flag for package in args.package for flag in ("-p", package)]
    scope = packages or ["-p", LIBRARY, "-p", "android_host"]
    for target in targets:
        run(cargo("check", *scope, "--target", target), env)


def build(args: argparse.Namespace) -> None:
    """Builds the native libraries, then the APK unless `--rust-only` is given."""
    targets = chosen(args)
    env = toolchain_env(targets)
    benchmark = args.benchmark
    profile = "release" if benchmark or args.release else "debug"
    variant = "Benchmark" if benchmark else profile.capitalize()
    native_dir = ANDROID / "app"
    native_dir /= f"build/sonora/{variant.lower()}/jniLibs" if profile == "release" else "src/main/jniLibs"
    cargo_profile = ["--release"] if profile == "release" else []
    for target in targets:
        run(
            cargo(
                "rustc",
                "-p",
                LIBRARY,
                "--lib",
                "--crate-type",
                "cdylib",
                "--target",
                target,
                *cargo_profile,
            ),
            env,
        )
        libraries = native_dir / TARGETS[target]
        libraries.mkdir(parents=True, exist_ok=True)
        output = Path(env.get("CARGO_TARGET_DIR", ROOT / "target"))
        shutil.copy2(
            output / target / profile / f"lib{LIBRARY}.so",
            libraries / f"lib{LIBRARY}.so",
        )
        # The NDK's C++ runtime, which cpal's AAudio backend and the C++ shims link against.
        shared = Path(env["ANDROID_NDK_HOME"]) / "toolchains/llvm/prebuilt" / (
            "darwin-x86_64" if platform.system() == "Darwin" else "linux-x86_64"
        ) / "sysroot/usr/lib" / target / "libc++_shared.so"
        if shared.exists():
            shutil.copy2(shared, libraries / "libc++_shared.so")
    if args.rust_only:
        return
    gradle = ANDROID / "gradlew"
    tool = str(gradle) if gradle.exists() else shutil.which("gradle")
    if tool is None:
        sys.exit("no Gradle: install it or generate the wrapper with `gradle wrapper`")
    abis = ",".join(TARGETS[target] for target in targets)
    # Replacing a native library in place can leave a large gap in the APK's ZIP archive.
    # Rerun only packaging so Gradle writes a fresh ZIP and reuses the other outputs.
    run(
        [
            tool,
            "--max-workers=2",
            "--no-daemon",
            f"-PsonoraAbis={abis}",
            f":app:package{variant}",
            "--rerun",
            f":app:assemble{variant}",
        ],
        env,
        ANDROID,
    )


def adb() -> str:
    tool = shutil.which("adb") or str(sdk() / "platform-tools/adb")
    if not Path(tool).exists():
        sys.exit("adb is not installed")
    return tool


def install(args: argparse.Namespace) -> None:
    if not args.no_build:
        build(args)
    run([adb(), "install", "-r", str(APK)])


def launch(args: argparse.Namespace) -> None:
    install(args)
    run([adb(), "shell", "am", "start", "-n", ACTIVITY])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)

    checking = commands.add_parser("check", help="type-check for Android")
    checking.add_argument("--target", choices=TARGETS)
    checking.add_argument("-p", "--package", action="append", default=[])
    checking.set_defaults(run=check)

    for name, action, about in (
        ("build", build, "build the library and the APK"),
        ("install", install, "build and install the APK"),
        ("run", launch, "build, install and start the app"),
    ):
        command = commands.add_parser(name, help=about)
        command.add_argument("--target", choices=TARGETS)
        command.add_argument("--rust-only", action="store_true")
        if name == "build":
            variants = command.add_mutually_exclusive_group()
            variants.add_argument(
                "--release",
                action="store_true",
                help="build the optimized unsigned APK for signing",
            )
            variants.add_argument(
                "--benchmark",
                action="store_true",
                help="package optimized code in a separate profiling app",
            )
        else:
            command.add_argument("--no-build", action="store_true")
            command.set_defaults(benchmark=False, release=False)
        command.set_defaults(run=action)

    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
