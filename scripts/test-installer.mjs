// Installs the installers that `npm run release` made, checks that the installed program starts and removes it again.
// It changes the system, so it is meant for the clean machines of CI (see .github/workflows/release.yml).
// Windows: the installer for the current user. Linux: the .deb (with sudo, and a display such as xvfb-run) and the
// contents of the AppImage. macOS: the app in the .dmg.
// Usage: node scripts/test-installer.mjs --yes-change-this-system

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

if (!process.argv.includes("--yes-change-this-system")) {
    console.error("This installs and removes the program. Run it with --yes-change-this-system, e.g. in CI.");
    process.exit(2);
}

const root = path.join(import.meta.dirname, "..");
const bundles = path.join(root, "target", "release", "bundle");
const config = JSON.parse(readFileSync(path.join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const { productName: PRODUCT, mainBinaryName: BINARY, identifier } = config;

/** Where the program keeps the library and the settings. */
const data = path.join(
    {
        win32: process.env.APPDATA ?? "",
        linux: process.env.XDG_DATA_HOME ?? path.join(homedir(), ".local", "share"),
        darwin: path.join(homedir(), "Library", "Application Support"),
    }[process.platform],
    identifier
);
// The data is deleted between the tests, so never run this where the program is in use.
if (existsSync(data)) {
    console.error(`${data} exists, so amp# has been used on this computer. This test is only for clean machines.`);
    process.exit(2);
}

/** The one file of a bundle folder with the extension. */
const bundle = (folder, extension) => {
    const names = readdirSync(path.join(bundles, folder)).filter(name => name.endsWith(extension));
    assert.equal(names.length, 1, `one ${extension} in ${folder}: ${names}`);
    return path.join(bundles, folder, names[0]);
};

const run = (program, args, options = {}) => {
    console.log(`  > ${program} ${args.join(" ")}`);
    return execFileSync(program, args, { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", ...options });
};

const waitUntil = async (what, check, timeout = 60_000) => {
    const deadline = Date.now() + timeout;
    while (!check()) {
        assert.ok(Date.now() < deadline, `Timeout: ${what}`);
        await sleep(250);
    }
};

/** Starts the installed program and waits until it has made a library. The machine may have no sound device. */
const checkStarts = async program => {
    console.log(`  starting ${program}`);
    const child = spawn(program, [], { stdio: "inherit" });
    let exited = false;
    const ended = new Promise(resolve =>
        child.on("exit", () => {
            exited = true;
            resolve();
        })
    );
    try {
        await waitUntil("a library in the data folder", () => {
            assert.ok(!exited, "the program ended");
            return existsSync(path.join(data, "library.sqlite"));
        });
        await sleep(5000);
        assert.ok(!exited, "the program ended after it had started");
    } finally {
        child.kill();
        await ended;
        await sleep(2000);
        rmSync(data, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
    }
};

const windows = async () => {
    // The .NET version is registered as "amp#", and the two must be able to be installed at the same time.
    const oldVersion = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\amp#";
    const oldUninstaller = "C:\\old amp\\uninstall.exe";
    run("reg", ["add", oldVersion, "/v", "UninstallString", "/d", oldUninstaller, "/f"]);
    const checkOldVersion = () => assert.ok(run("reg", ["query", oldVersion]).includes(oldUninstaller), "the old version");

    const folder = path.join(process.env.LOCALAPPDATA, PRODUCT);
    run(bundle("nsis", "-setup.exe"), ["/S"]);
    const program = path.join(folder, `${BINARY}.exe`);
    assert.ok(existsSync(program), `${program} after installing`);
    checkOldVersion();
    await checkStarts(program);
    run(path.join(folder, "uninstall.exe"), ["/S"]);
    // The uninstaller goes on in the background.
    await waitUntil("the uninstaller", () => !existsSync(program));
    checkOldVersion();
    run("reg", ["delete", oldVersion, "/f"]);
    console.log("  NSIS passed");
};

const linux = async () => {
    const deb = bundle("deb", ".deb");
    const name = run("dpkg-deb", ["-f", deb, "Package"]).trim();
    run("sudo", ["apt-get", "install", "-y", deb]);
    const files = run("dpkg", ["-L", name]).split("\n");
    const program = files.find(file => file.startsWith("/usr/bin/") && statSync(file).isFile());
    assert.ok(program !== undefined, `a program in /usr/bin: ${files.join(" ")}`);
    assert.ok(
        files.some(file => file.endsWith(".desktop")),
        "a .desktop file"
    );
    await checkStarts(program);
    run("sudo", ["apt-get", "remove", "-y", name]);
    assert.ok(!existsSync(program), `${program} after removing the package`);
    console.log("  deb passed");

    // An AppImage needs FUSE to run, so its contents are run instead.
    const extracted = mkdtempSync(path.join(tmpdir(), "amp-sharp-appimage-"));
    run(bundle("appimage", ".AppImage"), ["--appimage-extract"], { cwd: extracted });
    await checkStarts(path.join(extracted, "squashfs-root", "AppRun"));
    console.log("  AppImage passed");
    bundle("rpm", ".rpm");
};

const macos = async () => {
    const mount = mkdtempSync(path.join(tmpdir(), "amp-sharp-dmg-"));
    // The disk image shows the license (see licenseFile in tauri.conf.json) and waits until it is accepted.
    run("hdiutil", ["attach", bundle("dmg", ".dmg"), "-nobrowse", "-mountpoint", mount], {
        input: "Y\n".repeat(50),
        stdio: ["pipe", "pipe", "inherit"],
    });
    try {
        const copy = path.join(mkdtempSync(path.join(tmpdir(), "amp-sharp-app-")), `${PRODUCT}.app`);
        run("cp", ["-R", path.join(mount, `${PRODUCT}.app`), copy]);
        await checkStarts(path.join(copy, "Contents", "MacOS", BINARY));
    } finally {
        run("hdiutil", ["detach", mount]);
    }
    console.log("  dmg passed");
};

await { win32: windows, linux, darwin: macos }[process.platform]();
console.log("The installers passed.");
process.exit(0);
