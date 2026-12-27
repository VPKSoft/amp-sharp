import assert from "node:assert/strict";
import { test } from "vitest";
import { prepareRelease, releaseNotes } from "./release.mjs";

test("the notes of a release are its section of CHANGELOG.md", () => {
    const changelog = "# Changes\n\n## Unreleased\n\n## 1.1.0 - 2027-01-02\n\n- New.\n\n## 1.0.0 - 2026-12-20\n\n- Old.\n";
    assert.equal(releaseNotes(changelog, "1.1.0"), "- New.");
    assert.equal(releaseNotes(changelog, "1.0.0"), "- Old.");
    assert.throws(() => releaseNotes(changelog, "1.2.0"), /no "## 1\.2\.0"/);
    assert.throws(() => releaseNotes(changelog, "1.1.00"));
});

test("latest.json names a signed bundle for every system and installer", () => {
    const signed = name => ({ name, signature: `signature of ${name}\n` });
    const { assets, manifest } = prepareRelease(
        [
            signed("amp-sharp_1.0.0_x64-setup.exe"),
            signed("amp-sharp_1.0.0_amd64.AppImage"),
            signed("amp-sharp_1.0.0_amd64.deb"),
            signed("amp-sharp-1.0.0-1.x86_64.rpm"),
            signed("amp-sharp.app.tar.gz"),
            { name: "amp-sharp_1.0.0_aarch64.dmg" },
        ],
        { version: "1.0.0", notes: "- New.", date: "2026-12-20T00:00:00.000Z" }
    );
    const url = asset => `https://github.com/VPKSoft/amp-sharp/releases/download/v1.0.0/${asset}`;
    const entry = (asset, name) => ({ signature: `signature of ${name}`, url: url(asset) });
    const setup = entry("amp-sharp_1.0.0_x64-setup.exe", "amp-sharp_1.0.0_x64-setup.exe");
    const image = entry("amp-sharp_1.0.0_amd64.AppImage", "amp-sharp_1.0.0_amd64.AppImage");
    const app = entry("amp-sharp_1.0.0_aarch64.app.tar.gz", "amp-sharp.app.tar.gz");
    assert.deepEqual(manifest, {
        version: "1.0.0",
        notes: "- New.",
        pub_date: "2026-12-20T00:00:00.000Z",
        platforms: {
            "windows-x86_64": setup,
            "windows-x86_64-nsis": setup,
            "linux-x86_64": image,
            "linux-x86_64-appimage": image,
            "linux-x86_64-deb": entry("amp-sharp_1.0.0_amd64.deb", "amp-sharp_1.0.0_amd64.deb"),
            "linux-x86_64-rpm": entry("amp-sharp-1.0.0-1.x86_64.rpm", "amp-sharp-1.0.0-1.x86_64.rpm"),
            "darwin-aarch64": app,
            "darwin-aarch64-app": app,
        },
    });
    // Every file goes to the release, also the disk image.
    assert.equal(assets.length, 6);
    assert.ok(assets.every(({ asset }) => !asset.includes(" ")));
});

test("a bundle without a processor in its name is refused", () => {
    assert.throws(
        () => prepareRelease([{ name: "App.AppImage", signature: "s" }], { version: "1.0.0", notes: "", date: "" }),
        /No processor/
    );
});
