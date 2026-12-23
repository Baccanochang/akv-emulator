import React, { useState, useEffect } from "react";
import { invoke } from "./bridge";
import {
    KeyRound,
    RefreshCw,
    Plus,
    Trash2,
    History,
    RotateCcw,
    X,
} from "lucide-react";

type Summary = { kid: string; attributes: { created: number } };
type Detail = {
    key: { kid: string; kty: string; key_ops: string[]; n: string; e: string };
};
const call = <T,>(action: string, body: object = {}) =>
    invoke<T>("keys", { action, body });
const nameOf = (r: Summary) => new URL(r.kid).pathname.split("/")[2];
const versionOf = (r: Summary) => new URL(r.kid).pathname.split("/")[3];
export default function Keys() {
    const [rows, setRows] = useState<Summary[]>([]);
    const [versions, setVersions] = useState<Summary[]>([]);
    const [detail, setDetail] = useState<Detail>();
    const [name, select] = useState("");
    const [trash, setTrash] = useState(false);
    const [modal, edit] = useState<string | null>(null);
    const [error, warn] = useState("");
    const [busy, lock] = useState(false);
    const [test, result] = useState("");
    const [confirm, setConfirm] = useState(false);
    async function run(fn: () => Promise<void>) {
        lock(true);
        warn("");
        result("");
        setConfirm(false);
        try {
            await fn();
        } catch (e) {
            warn(String(e));
        } finally {
            lock(false);
        }
    }
    async function open(n: string, version?: string) {
        select(n);
        setDetail(undefined);
        setVersions([]);
        if (!n) return;
        setVersions(await call("versions", { name: n }));
        setDetail(await call("get", { name: n, version }));
    }
    async function reload(deleted: boolean, n?: string) {
        const list = await call<Summary[]>("list", { deleted });
        setTrash(deleted);
        setRows(list);
        const pick = n ?? (list[0] ? nameOf(list[0]) : "");
        if (!deleted) await open(pick);
        else {
            select(pick);
            setDetail(undefined);
            setVersions([]);
        }
    }
    useEffect(() => {
        void run(() => reload(false));
    }, []);
    function save(e: React.FormEvent<HTMLFormElement>) {
        e.preventDefault();
        const form = new FormData(e.currentTarget);
        void run(async () => {
            const n = String(form.get("name")),
                raw = String(form.get("jwk")).trim();
            if (raw) await call("import", { name: n, key: JSON.parse(raw) });
            else
                await call("create", {
                    name: n,
                    kty: "RSA",
                    key_size: Number(form.get("bits")),
                });
            edit(null);
            await reload(false, n);
        });
    }
    async function verify() {
        if (!detail) return;
        const bytes = await crypto.subtle.digest(
            "SHA-256",
            new TextEncoder().encode("AKV Studio"),
        );
        const digest = btoa(String.fromCharCode(...new Uint8Array(bytes)))
            .replaceAll("+", "-")
            .replaceAll("/", "_")
            .replaceAll("=", "");
        const params = {
            name,
            version: detail.key.kid.split("/").pop(),
            alg: "RS256",
        };
        const sig = await call<{ value: string }>("sign", {
            ...params,
            value: digest,
        });
        const check = await call<{ value: boolean }>("verify", {
            ...params,
            digest,
            value: sig.value,
        });
        result(check.value ? "RS256 签名验证通过" : "签名不匹配");
    }
    const alert = error && <p role="alert">{error}</p>;
    return (
        <>
            <div className="line">
                <h1>{trash ? "密钥回收站" : "Keys"}</h1>
                <button
                    className="outline end"
                    disabled={busy}
                    onClick={() => run(() => reload(!trash))}
                >
                    {trash ? "返回密钥" : "密钥回收站"}
                </button>
                {!trash && (
                    <button
                        className="primary"
                        disabled={busy}
                        onClick={() => edit("")}
                    >
                        <Plus />
                        新建密钥
                    </button>
                )}
            </div>
            {modal === null && alert}
            <div className="grid">
                <div className="panel">
                    <div className="line search">
                        RSA · {rows.length}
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
                            key={r.kid}
                            className={
                                "row " + (name === nameOf(r) ? "active" : "")
                            }
                            onClick={() =>
                                run(async () => {
                                    if (trash) select(nameOf(r));
                                    else await open(nameOf(r));
                                })
                            }
                        >
                            <KeyRound />
                            <div>
                                {nameOf(r)}
                                <small>
                                    {new Date(
                                        r.attributes.created * 1000,
                                    ).toLocaleString()}
                                </small>
                            </div>
                        </button>
                    ))}
                    {!rows.length && (
                        <p className="empty">
                            {trash ? "没有已删除的密钥" : "暂无 RSA 密钥"}
                        </p>
                    )}
                </div>
                <div className="panel detail">
                    {name ? (
                        <>
                            <small>RSA</small>
                            <h2>{name}</h2>
                            {detail && (
                                <>
                                    <label>
                                        <History />
                                        历史版本 · {versions.length}
                                    </label>
                                    <select
                                        value={detail.key.kid.split("/").pop()}
                                        disabled={busy}
                                        onChange={(e) =>
                                            run(() =>
                                                open(name, e.target.value),
                                            )
                                        }
                                    >
                                        {versions.map((r) => (
                                            <option
                                                key={r.kid}
                                                value={versionOf(r)}
                                            >
                                                {versionOf(r)}
                                            </option>
                                        ))}
                                    </select>
                                    <label>可用操作</label>
                                    <code>{detail.key.key_ops.join(", ")}</code>
                                    <label>公钥 JWK</label>
                                    <textarea
                                        readOnly
                                        rows={6}
                                        value={JSON.stringify(
                                            detail.key,
                                            null,
                                            2,
                                        )}
                                    />
                                    {detail.key.key_ops.includes("sign") && (
                                        <button
                                            disabled={busy}
                                            className="outline"
                                            onClick={() => run(verify)}
                                        >
                                            测试签名与验签
                                        </button>
                                    )}
                                    <p>{test}</p>
                                </>
                            )}
                            <div className="line actions">
                                {trash ? (
                                    <>
                                        <button
                                            disabled={busy}
                                            className="primary"
                                            onClick={() =>
                                                run(async () => {
                                                    await call("recover", {
                                                        name,
                                                    });
                                                    await reload(false, name);
                                                })
                                            }
                                        >
                                            <RotateCcw />
                                            恢复
                                        </button>
                                        <button
                                            className="danger end"
                                            disabled={busy}
                                            onClick={() =>
                                                confirm
                                                    ? run(async () => {
                                                          await call("purge", {
                                                              name,
                                                          });
                                                          await reload(true);
                                                      })
                                                    : setConfirm(true)
                                            }
                                        >
                                            {confirm
                                                ? "确认永久清除全部版本"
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
                                                    await reload(false);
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
                            <KeyRound />
                            <h3>{busy ? "加载中" : "选择密钥查看版本"}</h3>
                        </div>
                    )}
                </div>
            </div>
            {modal !== null && (
                <div className="overlay">
                    <form onSubmit={save}>
                        <div className="line">
                            <h2>生成或导入 RSA 密钥</h2>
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
                            生成位数
                            <select name="bits">
                                {[2048, 3072, 4096].map((n) => (
                                    <option key={n}>{n}</option>
                                ))}
                            </select>
                        </label>
                        <label>
                            导入 JWK（填写时优先使用）
                            <textarea
                                name="jwk"
                                rows={4}
                                placeholder="仅限本地测试密钥"
                            />
                        </label>
                        <button disabled={busy} className="primary">
                            {busy ? "正在处理…" : "保存密钥"}
                        </button>
                    </form>
                </div>
            )}
        </>
    );
}
