#!/usr/bin/env python3
"""静态守卫：crate 依赖方向、前端分层、IPC 命令契约。CI 与本地共用。"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TAURI = ROOT / "src-tauri"
CRATES = TAURI / "crates"

BASE = {"pf-core", "pf-storage"}
CAPABILITY = {"pf-codec", "pf-image", "pf-ai", "pf-annotation", "pf-animation"}
BUSINESS = {"pf-rules", "pf-scheduler"}
INTERFACE = {"pf-ipc"}
ALL_CRATES = BASE | CAPABILITY | BUSINESS | INTERFACE

ALLOWED: dict[str, set[str]] = {
    "pf-core": set(),
    "pf-storage": {"pf-core"},
    "pf-codec": {"pf-core"},
    "pf-image": {"pf-core"},
    "pf-ai": {"pf-core"},
    "pf-annotation": {"pf-core"},
    "pf-animation": {"pf-core", "pf-codec", "pf-image", "pf-annotation"},
    "pf-rules": {"pf-core", "pf-storage"},
    "pf-scheduler": {
        "pf-core", "pf-storage", "pf-codec", "pf-image", "pf-ai",
        "pf-annotation", "pf-animation", "pf-rules",
    },
    "pf-ipc": ALL_CRATES - {"pf-ipc"},
}

EXPECTED_COMMANDS = [
    "open_image", "decode_bytes", "detect_sensitive", "apply_mask", "add_annotation",
    "update_annotation", "delete_annotation",
    "crop_image", "resize_image", "apply_preset", "render_preview", "convert",
    "clear_metadata", "infer_superres", "inpaint", "matting", "build_animation",
    "run_batch", "cancel_job", "save_recipe", "list_recipes", "rename_output",
    "download_model", "export_metrics",
]
EXPECTED_EVENTS = [
    "job:progress", "job:status", "job:finished", "detect:complete",
    "model:download-progress",
]

FRONTEND_RULES = [
    ("components", re.compile(r"^(?:@tauri-apps/|\.\./hooks/|\.\./\.\./hooks/)"), "组件不得直接调用 IPC 或 hooks"),
    ("hooks", re.compile(r"^(?:\.\./components/|\.\./\.\./components/|\.\./views/|\.\./\.\./views/)"), "hooks 不得依赖组件或视图"),
    ("store", re.compile(r"^(?:@tauri-apps/|\.\./hooks/|\.\./\.\./hooks/|\.\./components/|\.\./\.\./components/)"), "store 不得反向依赖 hooks/组件/IPC"),
    ("utils", re.compile(r"^(?:@tauri-apps/|\.\./hooks/|\.\./\.\./hooks/|\.\./components/|\.\./\.\./components/)"), "通用工具不得依赖 hooks/组件"),
]


def manifests() -> dict[str, dict]:
    result = {}
    for path in sorted(CRATES.glob("*/Cargo.toml")):
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        result[data["package"]["name"]] = data
    return result


def check_crates(errors: list[str]) -> None:
    data = manifests()
    if set(data) != ALL_CRATES:
        errors.append(f"crate 集合不符：缺少 {sorted(ALL_CRATES - set(data))}，多出 {sorted(set(data) - ALL_CRATES)}")

    for name, manifest in data.items():
        deps = set(manifest.get("dependencies", {}))
        pf_deps = {dep for dep in deps if dep.startswith("pf-")}
        illegal = pf_deps - ALLOWED.get(name, set())
        if illegal:
            errors.append(f"{name} 非法依赖：{sorted(illegal)}；允许：{sorted(ALLOWED.get(name, set()))}")
        if name in BASE | CAPABILITY and "tauri" in deps:
            errors.append(f"{name} 属于基础层/能力层，禁止依赖 tauri")
        if name in CAPABILITY and "rusqlite" in deps:
            errors.append(f"{name} 属于能力层，禁止直接访问 SQLite")

        source_root = CRATES / name / "src"
        for source in source_root.rglob("*.rs"):
            text = source.read_text(encoding="utf-8")
            used = set(re.findall(r"\bpf_[a-z_]+\s*::", text))
            used = {item[:-2].strip().replace("_", "-") for item in used}
            unknown = used - pf_deps
            if unknown:
                errors.append(f"{source.relative_to(ROOT)} 使用了未声明依赖：{sorted(unknown)}")

    app_manifest = tomllib.loads((TAURI / "Cargo.toml").read_text(encoding="utf-8"))
    app_deps = set(app_manifest.get("dependencies", {}))
    if ALL_CRATES - app_deps:
        errors.append(f"app crate 缺少装配依赖：{sorted(ALL_CRATES - app_deps)}")


def check_frontend(errors: list[str]) -> None:
    for folder, pattern, message in FRONTEND_RULES:
        for source in (ROOT / "src" / folder).rglob("*.ts*"):
            text = source.read_text(encoding="utf-8")
            for module in re.findall(r"from\s+['\"]([^'\"]+)['\"]", text):
                if pattern.match(module):
                    errors.append(f"{source.relative_to(ROOT)} 违反前端分层：{message}（{module}）")


def check_contracts(errors: list[str]) -> None:
    contract_text = (CRATES / "pf-ipc" / "src" / "contracts.rs").read_text(encoding="utf-8")
    commands_block = re.search(r"COMMANDS:\s*\[&str;\s*\d+\]\s*=\s*\[(.*?)\];", contract_text, re.S)
    events_block = re.search(r"EVENTS:\s*\[&str;\s*\d+\]\s*=\s*\[(.*?)\];", contract_text, re.S)
    commands = re.findall(r'"([a-z_:]+)"', commands_block.group(1)) if commands_block else []
    event_constants = dict(re.findall(r'pub const (\w+):\s*&str\s*=\s*"([^"]+)"', contract_text))
    event_names = re.findall(r"\b(EVENT_[A-Z_]+)\b", events_block.group(1)) if events_block else []
    events = [event_constants.get(name, name) for name in event_names]
    if commands != EXPECTED_COMMANDS:
        errors.append(f"IPC 命令清单与 SDD 3.5.1 不一致：{commands}")
    if len(events) != len(EXPECTED_EVENTS) or set(events) != set(EXPECTED_EVENTS):
        errors.append(f"IPC 事件清单与 SDD 3.5.2 不一致：{events}")

    handler_text = (TAURI / "src" / "lib.rs").read_text(encoding="utf-8")
    handler_block = re.search(r"generate_handler!\[(.*?)\]\)", handler_text, re.S)
    registered = [item.strip() for item in handler_block.group(1).split(",") if item.strip()] if handler_block else []
    # app crate 通过完整路径引用 pf-ipc 宏；比较前仅去除路径前缀，不改变顺序或名称。
    registered = [item.rsplit("::", 1)[-1] for item in registered]
    if registered != EXPECTED_COMMANDS:
        errors.append(f"Tauri generate_handler 注册顺序/内容与契约不一致：{registered}")

    commands_source = (CRATES / "pf-ipc" / "src" / "commands.rs").read_text(encoding="utf-8")
    attribute_count = len(re.findall(r"#\[tauri::command\(rename_all\s*=\s*\"snake_case\"\)\]", commands_source))
    if attribute_count != len(EXPECTED_COMMANDS):
        errors.append(
            f"命令必须显式声明 snake_case 参数名（与前端 doc_id 等字段一致）："
            f"应有 {len(EXPECTED_COMMANDS)} 个，实际 {attribute_count} 个"
        )

    frontend_ipc = (ROOT / "src" / "hooks" / "useIpc.ts").read_text(encoding="utf-8")
    for command in EXPECTED_COMMANDS:
        if f"call('{command}'" not in frontend_ipc and f'call("{command}"' not in frontend_ipc:
            errors.append(f"前端 IPC 封装缺少命令：{command}")


def main() -> int:
    errors: list[str] = []
    check_crates(errors)
    check_frontend(errors)
    check_contracts(errors)
    if errors:
        print("架构守卫失败：")
        for error in errors:
            print(f"  - {error}")
        return 1
    print("架构守卫通过：10 crate 依赖方向、前端分层、24 条 IPC 命令与 5 类事件均符合 SDD。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
