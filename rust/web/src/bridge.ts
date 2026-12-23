import { invoke as ipc, isTauri } from "@tauri-apps/api/core";
export const desktop = isTauri();
export async function invoke<T>(
    command: string,
    args: Record<string, unknown> = {},
): Promise<T> {
    if (desktop) return ipc<T>(command, args);
    const response = await fetch("/admin/api/" + command, {
        method: "POST",
        headers: { "content-type": "application/json", "x-akv-studio": "1" },
        body: JSON.stringify(args),
        cache: "no-store",
    });
    const data = await response.json();
    if (!response.ok) throw new Error(data.error?.message ?? "请求失败");
    return data;
}
