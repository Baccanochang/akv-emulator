import React, { useEffect, useState } from "react";
import { invoke } from "./bridge";
import { Plus, X, FileBadge, RefreshCw, Trash2, Download } from "lucide-react";
type Cert = {
    id: string;
    cer: string;
    x5t: string;
    kid: string;
    sid: string;
    attributes: { exp: number };
    policy: {
        x509_props: { subject: string };
        secret_props: { contentType: string };
    };
};
const call = <T,>(action: string, body: object = {}) =>
    invoke<T>("certificates", { action, body });
const nameOf = (c: Cert) => c.id.split("/")[4];
const versionOf = (c: Cert) => c.id.split("/")[5];
const pem = "application/x-pem-file";
function download(name: string, data: string, plain = false) {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(
        new Blob(
            [
                plain
                    ? data
                    : Uint8Array.from(atob(data), (s) => s.charCodeAt(0)),
            ],
            { type: "application/octet-stream" },
        ),
    );
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 5000);
}
export default function Certificates() {
    const [rows, setRows] = useState<Cert[]>([]);
    const [versions, setVersions] = useState<Cert[]>([]);
    const [detail, setDetail] = useState<Cert>();
    const [trash, setTrash] = useState(false);
    const [modal, edit] = useState<string | null>(null);
    const [error, warn] = useState("");
    const [busy, lock] = useState(false);
    const [confirm, setConfirm] = useState("");
    const name = detail ? nameOf(detail) : "";
    async function run(fn: () => Promise<void>) {
        lock(true);
        warn("");
        setConfirm("");
        try {
            await fn();
        } catch (e) {
            warn(String(e));
        } finally {
            lock(false);
        }
    }
    async function open(name: string, deleted: boolean, version?: string) {
        setDetail(undefined);
        setVersions([]);
        if (!name) return;
        if (!deleted) setVersions(await call("versions", { name }));
        setDetail(await call("get", { name, version, deleted }));
    }
    async function reload(deleted: boolean, n?: string) {
        const list = await call<Cert[]>("list", { deleted });
        setTrash(deleted);
        setRows(list);
        await open(n ?? (list[0] ? nameOf(list[0]) : ""), deleted);
    }
    useEffect(() => {
        void run(() => reload(false));
    }, []);
    function save(e: React.FormEvent<HTMLFormElement>) {
        e.preventDefault();
        const form = new FormData(e.currentTarget);
        void run(async () => {
            const n = String(form.get("name")),
                file = form.get("file") as File;
            if (file.size) {
                const bytes = new Uint8Array(await file.arrayBuffer());
                let raw = "";
                for (let i = 0; i < bytes.length; i += 8192)
                    raw += String.fromCharCode(...bytes.subarray(i, i + 8192));
                await call("import", {
                    name: n,
                    value: btoa(raw),
                    pwd: form.get("pwd"),
                });
            } else {
                await call("create", {
                    name: n,
                    policy: {
                        issuer: { name: "Self" },
                        x509_props: {
                            subject: form.get("subject") || "CN=" + n,
                            validity_months: 12,
                        },
                        secret_props: { contentType: form.get("format") },
                    },
                });
            }
            edit(null);
            await reload(false, n);
        });
    }
    async function exportPair() {
        const response = await call<{ value: string; contentType: string }>(
            "export",
            { name, version: versionOf(detail!) },
        );
        const plain = response.contentType === pem;
        download(name + (plain ? ".pem" : ".pfx"), response.value, plain);
    }
    const alert = error && <p role="alert">{error}</p>;
    return (
        <>
            <div className="line">
                <h1>{trash ? "证书回收站" : "Certificates"}</h1>
                <button
                    className="outline end"
                    disabled={busy}
                    onClick={() => run(() => reload(!trash))}
                >
                    {trash ? "返回证书" : "证书回收站"}
                </button>
                {!trash && (
                    <button
                        className="primary"
                        disabled={busy}
                        onClick={() => edit("")}
                    >
                        <Plus />
                        新建证书
                    </button>
                )}
            </div>
            {modal === null && alert}
            <div className="grid">
                <div className="panel">
                    <div className="line search">
                        X.509 · {rows.length}
                        <button
                            className="end"
                            disabled={busy}
                            title="刷新"
                            onClick={() => run(() => reload(trash))}
                        >
                            <RefreshCw />
                        </button>
                    </div>
                    {rows.map((r) => (
                        <button
                            disabled={busy}
                            key={r.id}
                            className={
                                "row " + (name === nameOf(r) ? "active" : "")
                            }
                            onClick={() => run(() => open(nameOf(r), trash))}
                        >
                            <FileBadge />
                            <div>
                                {nameOf(r)}
                                <small>
                                    到期{" "}
                                    {new Date(
                                        r.attributes.exp * 1000,
                                    ).toLocaleDateString()}
                                </small>
                            </div>
                        </button>
                    ))}
                    {!rows.length && <p className="empty">暂无证书</p>}
                </div>
                <div className="panel detail">
                    {detail ? (
                        <>
                            <small>X.509</small>
                            <h2>{name}</h2>
                            {!trash && (
                                <select
                                    value={versionOf(detail)}
                                    disabled={busy}
                                    onChange={(e) =>
                                        run(() =>
                                            open(name, false, e.target.value),
                                        )
                                    }
                                >
                                    {versions.map((r) => (
                                        <option key={r.id} value={versionOf(r)}>
                                            {versionOf(r)}
                                        </option>
                                    ))}
                                </select>
                            )}
                            <label>主题</label>
                            <code>{detail.policy.x509_props.subject}</code>
                            <label>指纹</label>
                            <code>{detail.x5t}</code>
                            <label>关联 Key</label>
                            <code>{detail.kid}</code>
                            <label>关联 Secret</label>
                            <code>{detail.sid}</code>
                            {!trash && (
                                <div className="line actions">
                                    <button
                                        className="outline"
                                        onClick={() =>
                                            download(name + ".cer", detail.cer)
                                        }
                                    >
                                        <Download />
                                        公钥证书
                                    </button>
                                    <button
                                        disabled={busy}
                                        onClick={() =>
                                            confirm === "export"
                                                ? run(exportPair)
                                                : setConfirm("export")
                                        }
                                    >
                                        {confirm === "export"
                                            ? "确认导出无密码私钥"
                                            : "导出含私钥文件"}
                                    </button>
                                </div>
                            )}
                            <div className="line actions">
                                {trash ? (
                                    <>
                                        <button
                                            className="primary"
                                            disabled={busy}
                                            onClick={() =>
                                                run(async () => {
                                                    await call("recover", {
                                                        name,
                                                    });
                                                    await reload(false, name);
                                                })
                                            }
                                        >
                                            恢复关联资源
                                        </button>
                                        <button
                                            className="danger end"
                                            disabled={busy}
                                            onClick={() =>
                                                confirm === "purge"
                                                    ? run(async () => {
                                                          await call("purge", {
                                                              name,
                                                          });
                                                          await reload(true);
                                                      })
                                                    : setConfirm("purge")
                                            }
                                        >
                                            {confirm === "purge"
                                                ? "确认清除全部版本"
                                                : "永久清除"}
                                        </button>
                                    </>
                                ) : (
                                    <>
                                        <button
                                            className="outline"
                                            disabled={busy}
                                            onClick={() => edit(name)}
                                        >
                                            新版本
                                        </button>
                                        <button
                                            className="danger end"
                                            disabled={busy}
                                            onClick={() =>
                                                run(async () => {
                                                    await call("delete", {
                                                        name,
                                                    });
                                                    await reload(true, name);
                                                })
                                            }
                                        >
                                            <Trash2 />
                                            移至回收站
                                        </button>
                                    </>
                                )}
                            </div>
                        </>
                    ) : (
                        <div className="empty">
                            <FileBadge />
                            <h3>
                                {busy ? "正在处理证书" : "选择证书查看关联资源"}
                            </h3>
                        </div>
                    )}
                </div>
            </div>
            {modal !== null && (
                <div className="overlay">
                    <form onSubmit={save}>
                        <div className="line">
                            <h2>自签或导入证书</h2>
                            <button
                                disabled={busy}
                                className="end"
                                type="button"
                                onClick={() => edit(null)}
                            >
                                <X />
                            </button>
                        </div>
                        {alert}
                        <label>
                            名称
                            <input
                                name="name"
                                required
                                defaultValue={modal}
                                readOnly={!!modal}
                                pattern="[A-Za-z0-9\-]{1,127}"
                            />
                        </label>
                        <label>
                            自签主题
                            <input name="subject" placeholder="CN=localhost" />
                        </label>
                        <label>
                            自签格式
                            <select name="format">
                                <option value="application/x-pkcs12">
                                    PKCS#12
                                </option>
                                <option value={pem}>PEM</option>
                            </select>
                        </label>
                        <label>
                            导入含私钥文件（优先）
                            <input
                                name="file"
                                type="file"
                                accept=".pfx,.p12,.pem"
                            />
                        </label>
                        <label>
                            导入密码
                            <input
                                type="password"
                                autoComplete="new-password"
                                name="pwd"
                            />
                        </label>
                        <button disabled={busy} className="primary">
                            {busy ? "正在处理…" : "保存证书"}
                        </button>
                    </form>
                </div>
            )}
        </>
    );
}
