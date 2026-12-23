import React, { useState, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { invoke, desktop } from "./bridge";
import {
    Vault,
    KeyRound,
    Trash2,
    Plus,
    Search,
    RefreshCw,
    Eye,
    EyeOff,
    RotateCcw,
    Power,
    ChevronRight,
    ShieldCheck,
    X,
    Database,
    Copy,
    History,
} from "lucide-react";
import "./style.css";
import Keys from "./Keys";
import Certificates from "./Certificates";
import { FileBadge } from "lucide-react";

type Row = { name: string; version: string; created: number; deleted: boolean };
type Status = { running: boolean; port: number; dir: string };
const date = (r: Row) =>
    new Date(r.created * 1000).toLocaleString("zh-CN", { hour12: false });
function App() {
    const [purgeName, confirmPurge] = useState("");
    type Trust = {
        fingerprint: string;
        installed: boolean;
        supported: boolean;
    };
    const [tls, setTls] = useState<Trust>();
    const [panel, setPanel] = useState("secrets");
    const [rows, setRows] = useState<Row[]>([]);
    const [versions, setVersions] = useState<Row[]>([]);
    const [selected, select] = useState("");
    const [version, choose] = useState("");
    const [revealed, show] = useState<{
        version: string;
        value: string;
    } | null>(null);
    const [trash, bin] = useState(false);
    const [query, search] = useState("");
    const [error, warn] = useState("");
    const [status, setStatus] = useState<Status>();
    const [modal, edit] = useState<string | null>(null);
    const [busy, lock] = useState(false);
    const [notice, notify] = useState("");
    const visible = rows.filter(
        (r) =>
            r.deleted === trash &&
            r.name.toLowerCase().includes(query.toLowerCase()),
    );
    const item = visible.find((r) => r.name === selected) ?? visible[0];
    const current =
        versions.find(
            (v) =>
                v.version === version &&
                v.name.toLowerCase() === item?.name.toLowerCase(),
        ) ?? item;
    const secret =
        revealed && revealed.version === current?.version
            ? revealed.value
            : null;
    const url = status ? "https://localhost:" + status.port : "";
    async function run(fn: () => Promise<void>) {
        lock(true);
        warn("");
        try {
            await fn();
        } catch (e) {
            warn(String(e));
        } finally {
            lock(false);
        }
    }
    async function refresh() {
        show(null);
        setRows(await invoke<Row[]>("list"));
        setStatus(await invoke<Status>("service"));
    }
    useEffect(() => {
        void run(async () => {
            await refresh();
            setStatus(await invoke<Status>("service", { running: true }));
        });
        const sync = () => void run(refresh);
        window.addEventListener("akv-status", sync);
        return () => window.removeEventListener("akv-status", sync);
    }, []);
    useEffect(() => {
        let live = true;
        show(null);
        choose("");
        setVersions([]);
        if (item)
            invoke<Row[]>("list", { name: item.name })
                .then((v) => {
                    if (live) setVersions(v);
                })
                .catch((e) => warn(String(e)));
        return () => {
            live = false;
        };
    }, [item]);
    useEffect(() => {
        if (secret === null) return;
        const timer = setTimeout(() => show(null), 30000);
        return () => clearTimeout(timer);
    }, [revealed]);
    function tab(deleted: boolean) {
        bin(deleted);
        search("");
        select("");
        show(null);
    }
    function submit(e: React.FormEvent<HTMLFormElement>) {
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        const name = String(data.get("name"));
        void run(async () => {
            await invoke("save", { name, value: data.get("value") });
            edit(null);
            tab(false);
            select(name);
            await refresh();
        });
    }
    const alert = error && (
        <div role="alert">
            {error}
            <button
                type="button"
                aria-label="关闭提示"
                onClick={() => warn("")}
            >
                <X />
            </button>
        </div>
    );
    return (
        <main>
            <aside>
                <h2>
                    <Vault /> AKV Studio
                </h2>
                <small>本地保险库</small>
                {[false, true].map((t) => (
                    <button
                        key={String(t)}
                        className={
                            panel === "secrets" && trash === t
                                ? "nav on"
                                : "nav"
                        }
                        onClick={() => {
                            setPanel("secrets");
                            tab(t);
                            void run(refresh);
                        }}
                    >
                        {t ? <Trash2 /> : <KeyRound />}
                        {t ? "Secret 回收站" : "Secrets"}
                        <b>{rows.filter((r) => r.deleted === t).length}</b>
                    </button>
                ))}
                <button
                    className={panel === "keys" ? "nav on" : "nav"}
                    onClick={() => {
                        show(null);
                        setPanel("keys");
                    }}
                >
                    <KeyRound />
                    Keys
                </button>
                <button
                    className={panel === "certificates" ? "nav on" : "nav"}
                    onClick={() => {
                        show(null);
                        setPanel("certificates");
                    }}
                >
                    <FileBadge />
                    Certificates
                </button>
                <footer>
                    {desktop && (
                        <>
                            <button
                                className="nav"
                                onClick={() =>
                                    run(async () =>
                                        setTls(
                                            await invoke<Trust>("trust", {
                                                action: "status",
                                            }),
                                        ),
                                    )
                                }
                            >
                                HTTPS 证书
                            </button>
                            <button
                                className="nav"
                                onClick={() =>
                                    run(async () => {
                                        show(null);
                                        await invoke("minimize");
                                    })
                                }
                            >
                                隐藏到托盘
                            </button>
                        </>
                    )}
                    <small>
                        <Database /> SQLite · 本地存储
                    </small>
                    <p>{status?.dir}</p>
                    <span>仅用于开发测试</span>
                </footer>
            </aside>
            <section>
                <header>
                    <strong className={status?.running ? "ready" : ""}>
                        ● {status?.running ? "运行中" : "已停止"}
                    </strong>
                    <code>{url}</code>
                    {url && (
                        <button
                            title="复制地址"
                            onClick={() =>
                                run(async () => {
                                    await navigator.clipboard.writeText(url);
                                    notify("地址已复制");
                                    setTimeout(() => notify(""), 1800);
                                })
                            }
                        >
                            <Copy />
                            {notice}
                        </button>
                    )}
                    {desktop && (
                        <button
                            className="outline end"
                            disabled={busy}
                            onClick={() =>
                                run(async () =>
                                    setStatus(
                                        await invoke<Status>("service", {
                                            running: !status?.running,
                                        }),
                                    ),
                                )
                            }
                        >
                            <Power />
                            {status?.running ? "停止服务" : "启动服务"}
                        </button>
                    )}
                </header>
                <article>
                    {!modal && alert}
                    {panel === "certificates" ? (
                        <Certificates />
                    ) : panel === "keys" ? (
                        <Keys />
                    ) : (
                        <>
                            <div className="line">
                                <h1>{trash ? "回收站" : "Secrets"}</h1>
                                {!trash && (
                                    <button
                                        className="primary end"
                                        onClick={() => edit("")}
                                    >
                                        <Plus />
                                        新建 Secret
                                    </button>
                                )}
                            </div>
                            <div className="grid">
                                <div className="panel">
                                    <div className="line search">
                                        <Search />
                                        <input
                                            placeholder="搜索名称"
                                            value={query}
                                            onChange={(e) =>
                                                search(e.target.value)
                                            }
                                        />
                                        <button
                                            title="刷新"
                                            disabled={busy}
                                            onClick={() => run(refresh)}
                                        >
                                            <RefreshCw />
                                        </button>
                                    </div>
                                    {visible.map((r) => (
                                        <button
                                            key={r.version}
                                            className={
                                                "row " +
                                                (item === r ? "active" : "")
                                            }
                                            onClick={() => select(r.name)}
                                        >
                                            <KeyRound />
                                            <div>
                                                {r.name}
                                                <small>{date(r)}</small>
                                            </div>
                                            <ChevronRight className="end" />
                                        </button>
                                    ))}
                                    {!visible.length && (
                                        <p className="empty">
                                            {query
                                                ? "没有匹配的名称"
                                                : trash
                                                  ? "回收站为空"
                                                  : "暂无 Secret"}
                                        </p>
                                    )}
                                </div>
                                <div className="panel detail">
                                    {item && current ? (
                                        <React.Fragment key={item.version}>
                                            <small>
                                                {trash
                                                    ? "已删除"
                                                    : "SECRET 详情"}
                                            </small>
                                            <h2>{item.name}</h2>
                                            <label>
                                                <History />
                                                历史版本 · {versions.length}
                                            </label>
                                            <select
                                                value={current.version}
                                                onChange={(e) => {
                                                    choose(e.target.value);
                                                    show(null);
                                                }}
                                            >
                                                {versions.map((r, i) => (
                                                    <option
                                                        value={r.version}
                                                        key={r.version}
                                                    >
                                                        {date(r)} ·{" "}
                                                        {r.version.slice(0, 8)}
                                                        {i === 0
                                                            ? " (最新)"
                                                            : ""}
                                                    </option>
                                                ))}
                                            </select>
                                            <label>版本 ID</label>
                                            <code>{current.version}</code>
                                            {!trash && (
                                                <>
                                                    <label>Secret 值</label>
                                                    <div className="value line">
                                                        <pre>
                                                            {secret ??
                                                                "••••••••••••"}
                                                        </pre>
                                                        <button
                                                            disabled={busy}
                                                            className="end"
                                                            title={
                                                                secret === null
                                                                    ? "显示 30 秒"
                                                                    : "隐藏"
                                                            }
                                                            onClick={() =>
                                                                run(async () =>
                                                                    show(
                                                                        secret ===
                                                                            null
                                                                            ? {
                                                                                  version:
                                                                                      current.version,
                                                                                  value: await invoke<string>(
                                                                                      "reveal",
                                                                                      {
                                                                                          name: item.name,
                                                                                          version:
                                                                                              current.version,
                                                                                      },
                                                                                  ),
                                                                              }
                                                                            : null,
                                                                    ),
                                                                )
                                                            }
                                                        >
                                                            {secret === null ? (
                                                                <Eye />
                                                            ) : (
                                                                <EyeOff />
                                                            )}
                                                        </button>
                                                    </div>
                                                </>
                                            )}
                                            <div className="line actions">
                                                {!trash && (
                                                    <button
                                                        className="outline"
                                                        onClick={() =>
                                                            edit(item.name)
                                                        }
                                                    >
                                                        <Plus />
                                                        新版本
                                                    </button>
                                                )}
                                                <button
                                                    disabled={busy}
                                                    className={
                                                        trash
                                                            ? "primary"
                                                            : "danger end"
                                                    }
                                                    onClick={() =>
                                                        run(async () => {
                                                            await invoke(
                                                                "recycle",
                                                                {
                                                                    name: item.name,
                                                                    deleted:
                                                                        !trash,
                                                                },
                                                            );
                                                            await refresh();
                                                        })
                                                    }
                                                >
                                                    {trash ? (
                                                        <RotateCcw />
                                                    ) : (
                                                        <Trash2 />
                                                    )}
                                                    {trash
                                                        ? "恢复全部版本"
                                                        : "移至回收站"}
                                                </button>
                                            </div>
                                            {trash && (
                                                <button
                                                    className="danger"
                                                    onClick={() =>
                                                        confirmPurge(item.name)
                                                    }
                                                >
                                                    永久清除
                                                </button>
                                            )}
                                        </React.Fragment>
                                    ) : (
                                        <div className="empty">
                                            <ShieldCheck size={42} />
                                            <h3>
                                                {trash
                                                    ? "已删除的版本可在这里恢复"
                                                    : "管理本地测试数据"}
                                            </h3>
                                            {!trash && !query && (
                                                <button
                                                    className="outline"
                                                    onClick={() => edit("")}
                                                >
                                                    创建第一个 Secret
                                                </button>
                                            )}
                                        </div>
                                    )}
                                </div>
                            </div>
                        </>
                    )}
                </article>
            </section>
            {tls && (
                <div className="overlay">
                    <form onSubmit={(e) => e.preventDefault()}>
                        <div className="line">
                            <h2>本地 HTTPS 证书</h2>
                            <button
                                type="button"
                                className="end"
                                onClick={() => setTls(undefined)}
                            >
                                <X />
                            </button>
                        </div>
                        <p>{status?.dir}/localhost.pem</p>
                        <label>SHA-1 指纹</label>
                        <code>{tls.fingerprint}</code>
                        <p>
                            {tls.supported
                                ? tls.installed
                                    ? "已在当前用户的受信任根证书库中。移除后部分客户端将无法连接。"
                                    : "尚未在当前用户的受信任根证书库中找到此证书。确认安装后，系统将信任该本地开发证书。"
                                : "请通过系统证书管理工具按需信任。"}
                        </p>
                        {alert}
                        {tls.supported && (
                            <button
                                className="primary"
                                disabled={busy}
                                type="button"
                                onClick={() =>
                                    run(async () =>
                                        setTls(
                                            await invoke<Trust>("trust", {
                                                action: tls.installed
                                                    ? "remove"
                                                    : "install",
                                                fingerprint: tls.fingerprint,
                                            }),
                                        ),
                                    )
                                }
                            >
                                {tls.installed
                                    ? "确认移除信任"
                                    : "确认安装到当前用户"}
                            </button>
                        )}
                    </form>
                </div>
            )}
            {purgeName && (
                <div className="overlay">
                    <form onSubmit={(e) => e.preventDefault()}>
                        <h2>永久清除 {purgeName}？</h2>
                        <p>将清除全部版本，此操作无法撤销。</p>
                        <button onClick={() => confirmPurge("")}>取消</button>
                        <button
                            className="danger"
                            disabled={busy}
                            onClick={() =>
                                run(async () => {
                                    const name = purgeName;
                                    confirmPurge("");
                                    await invoke("purge", { name });
                                    await refresh();
                                })
                            }
                        >
                            确认清除全部版本
                        </button>
                    </form>
                </div>
            )}
            {modal !== null && (
                <div className="overlay">
                    <form onSubmit={submit}>
                        <div className="line">
                            <h2>{modal ? "添加版本" : "新建 Secret"}</h2>
                            <button
                                type="button"
                                className="end"
                                onClick={() => edit(null)}
                            >
                                <X />
                            </button>
                        </div>
                        {alert}
                        <label>
                            名称
                            <input
                                autoFocus={!modal}
                                name="name"
                                required
                                pattern="[A-Za-z0-9\-]{1,127}"
                                defaultValue={modal}
                                readOnly={!!modal}
                                placeholder="database-url"
                            />
                        </label>
                        <label>
                            测试值
                            <input
                                type="password"
                                required
                                name="value"
                                autoFocus={!!modal}
                                autoComplete="new-password"
                            />
                        </label>
                        <p>
                            同名写入会创建新版本。数据以明文保存在本机，请勿填写真实凭据。
                        </p>
                        <button className="primary" disabled={busy}>
                            保存版本
                        </button>
                    </form>
                </div>
            )}
        </main>
    );
}
createRoot(document.getElementById("root")!).render(<App />);
