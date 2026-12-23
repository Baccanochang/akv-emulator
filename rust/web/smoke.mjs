import { chromium } from "playwright-core";
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { readFileSync } from "node:fs";
import { get } from "node:https";
import assert from "node:assert/strict";
import net from "node:net";
async function port() {
    const s = net.createServer();
    await new Promise((r) => s.listen(0, "127.0.0.1", r));
    const p = s.address().port;
    await new Promise((r) => s.close(r));
    return p;
}
if (!process.argv[2])
    throw Error("Specify the path to the Windows desktop executable");
const debug = await port(),
    https = await port();
const user = mkdtempSync(join(tmpdir(), "akv-ui-"));
function readApi(path, token) {
    return new Promise((resolve, reject) => {
        get(
            {
                hostname: "127.0.0.1",
                port: https,
                path,
                ca: readFileSync(join(user, "localhost.pem")),
                headers: token ? { Authorization: "Bearer " + token } : {},
            },
            (response) => {
                let body = "";
                response.on("data", (chunk) => (body += chunk));
                response.on("end", () => resolve(body));
                response.on("error", reject);
            },
        ).on("error", reject);
    });
}
const proc = spawn(process.argv[2], [], {
    windowsHide: true,
    stdio: "inherit",
    env: {
        ...process.env,
        AKV_DATA_DIR: user,
        AKV_PORT: String(https),
        WEBVIEW2_USER_DATA_FOLDER: join(user, "view"),
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
            "--remote-debugging-port=" + debug,
    },
});
let browser, page;
try {
    for (let i = 0; i < 80 && !browser; i++) {
        await new Promise((r) => setTimeout(r, 350));
        if (proc.exitCode !== null)
            throw Error("Desktop exit " + proc.exitCode);
        try {
            browser = await chromium.connectOverCDP(
                "http://127.0.0.1:" + debug,
                { timeout: 2000 },
            );
        } catch {}
    }
    if (!browser) throw Error("WebView not ready");
    const ctx = browser.contexts()[0];
    page =
        ctx.pages()[0] ?? (await ctx.waitForEvent("page", { timeout: 10000 }));
    page.setDefaultTimeout(20000);
    await page.locator(".ready").waitFor();
    await page.getByRole("button", { name: "HTTPS 证书" }).click();
    await page.getByText("SHA-1 指纹").waitFor();
    await page.locator(".overlay .end").click();
    await page.locator(".primary.end").click();
    await page.locator("[name=name]").fill("studio-demo");
    await page.locator("[name=value]").fill("demo-value");
    await page.locator("form .primary").click();
    await page.locator(".value button").click();
    await page.getByText("demo-value").waitFor();
    await page.locator(".value button").click();
    await page.locator(".actions .outline").click();
    await page.locator("[name=value]").fill("another");
    await page.locator("form .primary").click();
    await page.waitForFunction(
        () => document.querySelectorAll("option").length === 2,
    );
    await page.locator("select").selectOption({ index: 1 });
    await page.locator(".value button").click();
    await page.getByText("demo-value").waitFor();
    await page.locator(".danger").click();
    await page.locator(".row").waitFor({ state: "detached" });
    await page.locator(".nav").nth(1).click();
    await page.locator(".actions button").click();
    await page.locator(".row").waitFor({ state: "detached" });
    await page.locator(".nav").first().click();
    await page.locator(".row").waitFor();
    await page.locator("header .end").click();
    await page.locator(".ready").waitFor({ state: "detached" });
    await page.locator("header .end").click();
    await page.locator(".ready").waitFor();
    const token = await readApi("/token");
    const latest = JSON.parse(await readApi("/secrets/studio-demo", token));
    assert.equal(latest.value, "another");
    await page.getByRole("button", { name: "Keys", exact: true }).click();
    await page.getByText("新建密钥").click();
    await page.locator("[name=name]").fill("desktop-key");
    await page.getByText("保存密钥").click();
    await page.getByText("测试签名与验签").click({ timeout: 60000 });
    await page.getByText("RS256 签名验证通过").waitFor();
    await page.locator(".danger").click();
    await page.getByText("密钥回收站").click();
    await page.getByRole("button", { name: "恢复", exact: true }).click();
    await page.getByText("测试签名与验签").waitFor();
    const key = JSON.parse(await readApi("/keys/desktop-key", token));
    assert.equal(key.key.kty, "RSA");
    assert(!("d" in key.key));
    await page
        .getByRole("button", { name: "Certificates", exact: true })
        .click();
    await page.getByText("新建证书").click();
    await page.locator("[name=name]").fill("desktop-site");
    await page.locator("[name=format]").selectOption("application/x-pem-file");
    await page.getByText("保存证书").click();
    await page.getByText("关联 Key").waitFor({ timeout: 60000 });
    const exported = JSON.parse(await readApi("/secrets/desktop-site", token));
    assert(exported.value.includes("BEGIN PRIVATE KEY"));
    await page.getByText("移至回收站").click();
    await page.getByText("恢复关联资源").click();
    await page.getByText("移至回收站").waitFor();
    const restored = JSON.parse(await readApi("/secrets/desktop-site", token));
    assert.equal(restored.id, exported.id);
    await page.getByText("新建证书").click();
    await page.locator("[name=name]").fill("desktop-import");
    await page.locator("[name=file]").setInputFiles({
        name: "local.pem",
        mimeType: "application/x-pem-file",
        buffer: Buffer.from(exported.value),
    });
    await page.getByText("保存证书").click();
    await page
        .getByRole("heading", { name: "desktop-import" })
        .waitFor({ timeout: 60000 });
    const source = JSON.parse(
        await readApi("/certificates/desktop-site", token),
    );
    const imported = JSON.parse(
        await readApi("/certificates/desktop-import", token),
    );
    assert.equal(source.cer, imported.cer);
    if (process.env.AKV_SCREENSHOT)
        await page.screenshot({ path: process.env.AKV_SCREENSHOT });
    console.log(
        "GUI: TLS status, secrets, restart, RSA, certificate import and linked recovery passed",
    );
} catch (e) {
    if (page) console.error("Failed on", page.url());
    throw e;
} finally {
    await browser?.close();
    proc.kill();
}
