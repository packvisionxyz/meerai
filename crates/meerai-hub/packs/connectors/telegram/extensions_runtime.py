#!/usr/bin/env python3
"""Workspace extension loader and hook runtime for Meerai Hub Telegram connectors."""

from __future__ import annotations

import copy
import importlib.util
import inspect
import os
import re
import sys
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from pathlib import Path
from types import MappingProxyType
from typing import Any

import yaml

EXT_API_VERSION = 1
RESERVED_LOCAL_COMMANDS = frozenset({"whoami"})
MAX_EXTENSION_COMMANDS = 100
MAX_EXTENSION_ERRORS = 10

_COMMAND_RE = re.compile(r"^[a-z0-9_]{1,32}$")
_MODULE_PREFIX = "meerai_tg_ext_"


def safe_config_snapshot(config: dict[str, Any]) -> MappingProxyType[str, Any]:
    filtered = {
        str(k): copy.deepcopy(v)
        for k, v in config.items()
        if "token" not in str(k).lower() and "secret" not in str(k).lower()
    }
    return MappingProxyType(filtered)


def is_valid_command_name(raw: str) -> str | None:
    cmd = raw.strip().lstrip("/").lower()
    if not cmd or cmd in RESERVED_LOCAL_COMMANDS:
        return None
    if not _COMMAND_RE.match(cmd):
        return None
    return cmd


def is_valid_thread_key(value: Any) -> str | None:
    if value is None:
        return None
    key = str(value).strip()
    if not key or key == "hub-ops" or len(key) > 64:
        return None
    if any(ord(ch) < 32 or ord(ch) == 127 for ch in key):
        return None
    return key


def parse_message_thread_id(value: Any) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value if value > 0 else None
    text = str(value).strip()
    if not text:
        return None
    try:
        parsed = int(text)
    except ValueError:
        return None
    return parsed if parsed > 0 else None


@dataclass(frozen=True)
class DeclarativeCommand:
    command: str
    description: str
    mode: str
    prompt_prefix: str = ""
    prompt_template: str = ""
    thread_key: str | None = None
    reply: str = ""


@dataclass(frozen=True)
class OutboundMatch:
    event: tuple[str, ...] = ()
    text_contains: str = ""
    title_contains: str = ""
    thread_key: str = ""


@dataclass(frozen=True)
class OutboundRoute:
    match: OutboundMatch
    chat_id: str | None = None
    message_thread_id: int | None = None
    suppress: bool = False
    title_prefix: str = ""


@dataclass
class DeclarativeExtensions:
    commands: list[DeclarativeCommand] = field(default_factory=list)
    outbound_routes: list[OutboundRoute] = field(default_factory=list)
    suppress_events: set[str] = field(default_factory=set)


@dataclass
class PythonPlugin:
    name: str
    path: Path
    register_commands: Callable[..., Any] | None = None
    on_inbound: Callable[..., Any] | None = None
    on_outbound: Callable[..., Any] | None = None
    on_action: Callable[..., Any] | None = None


class ExtensionContext:
    api_version: int = EXT_API_VERSION

    def __init__(
        self,
        *,
        connector_id: str,
        workspace: str,
        default_chat_id: str,
        config: dict[str, Any],
        log_fn: Callable[[str], None],
        is_allowed_fn: Callable[[str, str], bool],
        send_message_fn: Callable[..., Awaitable[dict[str, Any]]],
        send_typing_fn: Callable[[str], Awaitable[None]],
    ) -> None:
        self.connector_id = connector_id
        self.workspace = workspace
        self.default_chat_id = default_chat_id
        self.config = safe_config_snapshot(config)
        self._log_fn = log_fn
        self._is_allowed_fn = is_allowed_fn
        self._send_message_fn = send_message_fn
        self._send_typing_fn = send_typing_fn

    def log(self, message: str) -> None:
        self._log_fn(f"[ext] {message}")

    def is_allowed(self, chat_id: str, sender_id: str = "") -> bool:
        return self._is_allowed_fn(str(chat_id or ""), str(sender_id or ""))

    async def send_message(
        self,
        text: str,
        *,
        chat_id: str | None = None,
        title: str = "",
        markdown: bool = True,
        message_thread_id: int | None = None,
    ) -> dict[str, Any]:
        return await self._send_message_fn(
            text=text,
            chat_id=chat_id,
            title=title,
            markdown=markdown,
            message_thread_id=message_thread_id,
        )

    async def send_typing(self, chat_id: str) -> None:
        await self._send_typing_fn(chat_id)


def _record_error(errors: list[str], log_fn: Callable[[str], None], message: str) -> None:
    log_fn(f"extension error: {message}")
    if len(errors) < MAX_EXTENSION_ERRORS:
        errors.append(message)


def load_declarative_extensions(
    base_dir: Path,
    errors: list[str],
    log_fn: Callable[[str], None],
) -> tuple[DeclarativeExtensions, bool]:
    yml_path = base_dir / "extensions.yml"
    if yml_path.is_symlink():
        _record_error(errors, log_fn, "extensions.yml must not be a symlink")
        return DeclarativeExtensions(), False
    if not yml_path.is_file():
        return DeclarativeExtensions(), False

    try:
        raw_text = yml_path.read_text(encoding="utf-8")
        data = yaml.safe_load(raw_text)
    except Exception as exc:  # noqa: BLE001
        _record_error(errors, log_fn, f"extensions.yml parse failed: {exc}")
        return DeclarativeExtensions(), True

    if data is None:
        return DeclarativeExtensions(), True
    if not isinstance(data, dict):
        _record_error(errors, log_fn, "extensions.yml root must be a YAML mapping")
        return DeclarativeExtensions(), True

    version = data.get("version", 1)
    if version != 1:
        _record_error(errors, log_fn, f"unsupported extensions.yml version {version!r}")
        return DeclarativeExtensions(), True

    result = DeclarativeExtensions()

    raw_suppress = data.get("suppress_events")
    if isinstance(raw_suppress, str):
        result.suppress_events = {p.strip() for p in raw_suppress.split(",") if p.strip()}
    elif isinstance(raw_suppress, list):
        result.suppress_events = {str(p).strip() for p in raw_suppress if str(p).strip()}
    elif raw_suppress is not None:
        _record_error(errors, log_fn, "extensions.yml suppress_events must be a list or string")

    raw_commands = data.get("commands") or []
    if not isinstance(raw_commands, list):
        _record_error(errors, log_fn, "extensions.yml commands must be a list")
        raw_commands = []
    for idx, entry in enumerate(raw_commands):
        if len(result.commands) >= MAX_EXTENSION_COMMANDS:
            break
        if not isinstance(entry, dict):
            _record_error(errors, log_fn, f"commands[{idx}] must be a mapping")
            continue
        cmd = is_valid_command_name(str(entry.get("command") or ""))
        if not cmd:
            _record_error(errors, log_fn, f"commands[{idx}] has invalid or reserved command name")
            continue
        mode = str(entry.get("mode") or "orchestrator").strip().lower()
        if mode not in ("orchestrator", "local"):
            _record_error(errors, log_fn, f"commands[{idx}] invalid mode {mode!r}")
            continue
        description = str(entry.get("description") or "").strip()[:256]
        reply = str(entry.get("reply") or "")
        if mode == "local" and not reply.strip():
            _record_error(errors, log_fn, f"commands[{idx}] ({cmd}) requires non-empty reply")
            continue
        raw_tk = entry.get("thread_key")
        thread_key = is_valid_thread_key(raw_tk)
        if raw_tk is not None and str(raw_tk).strip() and thread_key is None:
            _record_error(errors, log_fn, f"commands[{idx}] ({cmd}) has invalid thread_key")
            continue
        result.commands.append(
            DeclarativeCommand(
                command=cmd,
                description=description,
                mode=mode,
                prompt_prefix=str(entry.get("prompt_prefix") or ""),
                prompt_template=str(entry.get("prompt_template") or ""),
                thread_key=thread_key,
                reply=reply,
            )
        )

    raw_routes = data.get("outbound_routes") or []
    if not isinstance(raw_routes, list):
        _record_error(errors, log_fn, "extensions.yml outbound_routes must be a list")
        raw_routes = []
    for idx, entry in enumerate(raw_routes):
        if not isinstance(entry, dict):
            _record_error(errors, log_fn, f"outbound_routes[{idx}] must be a mapping")
            continue
        raw_match = entry.get("match") or {}
        if not isinstance(raw_match, dict):
            _record_error(errors, log_fn, f"outbound_routes[{idx}].match must be a mapping")
            continue
        raw_event = raw_match.get("event")
        if isinstance(raw_event, str):
            events = tuple(e.strip() for e in raw_event.split(",") if e.strip())
        elif isinstance(raw_event, list):
            events = tuple(str(e).strip() for e in raw_event if str(e).strip())
        else:
            events = ()
        match = OutboundMatch(
            event=events,
            text_contains=str(raw_match.get("text_contains") or ""),
            title_contains=str(raw_match.get("title_contains") or ""),
            thread_key=str(raw_match.get("thread_key") or "").strip(),
        )
        chat_id_raw = entry.get("chat_id")
        chat_id = str(chat_id_raw).strip() if chat_id_raw is not None and str(chat_id_raw).strip() else None
        raw_mt = entry.get("message_thread_id")
        thread_int = parse_message_thread_id(raw_mt)
        if raw_mt is not None and str(raw_mt).strip() and thread_int is None:
            _record_error(
                errors,
                log_fn,
                f"outbound_routes[{idx}] invalid message_thread_id {raw_mt!r}",
            )
            continue
        result.outbound_routes.append(
            OutboundRoute(
                match=match,
                chat_id=chat_id,
                message_thread_id=thread_int,
                suppress=bool(entry.get("suppress", False)),
                title_prefix=str(entry.get("title_prefix") or ""),
            )
        )

    return result, True


def _purge_loaded_plugin_modules() -> None:
    stale = [name for name in sys.modules if name.startswith(_MODULE_PREFIX)]
    for name in stale:
        sys.modules.pop(name, None)


def load_python_extensions(
    base_dir: Path,
    errors: list[str],
    log_fn: Callable[[str], None],
) -> list[PythonPlugin]:
    ext_dir = base_dir / "extensions"
    if ext_dir.is_symlink():
        _record_error(errors, log_fn, "extensions directory must not be a symlink")
        return []
    if not ext_dir.is_dir():
        return []

    _purge_loaded_plugin_modules()
    plugins: list[PythonPlugin] = []
    for path in sorted(ext_dir.iterdir(), key=lambda p: p.name):
        if path.name.startswith("_") or path.suffix != ".py":
            continue
        if path.is_symlink():
            _record_error(errors, log_fn, f"{path.name}: symlink extensions are refused")
            continue
        if not path.is_file():
            continue
        safe_stem = re.sub(r"[^a-zA-Z0-9_]", "_", path.stem)
        mod_name = f"{_MODULE_PREFIX}{os.getpid()}_{safe_stem}"
        try:
            spec = importlib.util.spec_from_file_location(mod_name, path)
            if spec is None or spec.loader is None:
                _record_error(errors, log_fn, f"{path.name}: could not build module spec")
                continue
            mod = importlib.util.module_from_spec(spec)
            sys.modules[mod_name] = mod
            spec.loader.exec_module(mod)
        except Exception as exc:  # noqa: BLE001
            sys.modules.pop(mod_name, None)
            _record_error(errors, log_fn, f"{path.name}: load failed ({exc})")
            continue

        api_version = getattr(mod, "EXT_API_VERSION", None)
        if api_version != EXT_API_VERSION:
            sys.modules.pop(mod_name, None)
            _record_error(
                errors,
                log_fn,
                f"{path.name}: unsupported EXT_API_VERSION {api_version!r} (expected {EXT_API_VERSION})",
            )
            continue

        plugins.append(
            PythonPlugin(
                name=path.name,
                path=path,
                register_commands=getattr(mod, "register_commands", None)
                if callable(getattr(mod, "register_commands", None))
                else None,
                on_inbound=getattr(mod, "on_inbound", None)
                if callable(getattr(mod, "on_inbound", None))
                else None,
                on_outbound=getattr(mod, "on_outbound", None)
                if callable(getattr(mod, "on_outbound", None))
                else None,
                on_action=getattr(mod, "on_action", None)
                if callable(getattr(mod, "on_action", None))
                else None,
            )
        )
    return plugins


def _safe_substitute(template: str, *, args: str, text: str) -> str:
    return template.replace("{args}", args).replace("{text}", text)


class ExtensionManager:
    def __init__(self, base_dir: Path, log_fn: Callable[[str], None]) -> None:
        self.base_dir = Path(base_dir)
        self._log_fn = log_fn
        self.errors: list[str] = []
        self.has_declarative = False
        self.declarative = DeclarativeExtensions()
        self.plugins: list[PythonPlugin] = []
        self.reload()

    def reload(self) -> None:
        self.errors = []
        self.declarative, self.has_declarative = load_declarative_extensions(
            self.base_dir, self.errors, self._log_fn
        )
        self.plugins = load_python_extensions(self.base_dir, self.errors, self._log_fn)

    def extra_suppressed_events(self) -> set[str]:
        return set(self.declarative.suppress_events)

    def summary_label(self) -> str:
        parts: list[str] = []
        if self.has_declarative:
            parts.append("extensions.yml")
        parts.extend(plugin.name for plugin in self.plugins)
        base = ", ".join(parts) if parts else "none"
        if not self.errors:
            return base
        suffix = "1 error" if len(self.errors) == 1 else f"{len(self.errors)} errors"
        return f"{base} ({suffix})"

    async def _call_hook(
        self, plugin: PythonPlugin, hook_name: str, fn: Callable[..., Any], *args: Any
    ) -> tuple[bool, Any]:
        try:
            result = fn(*args)
            if inspect.isawaitable(result):
                result = await result
            return True, result
        except Exception as exc:  # noqa: BLE001
            _record_error(self.errors, self._log_fn, f"{plugin.name}.{hook_name}: {exc}")
            return False, None

    async def collect_commands(self, ctx: ExtensionContext) -> list[tuple[str, str]]:
        by_name: dict[str, str] = {}
        for cmd in self.declarative.commands:
            if len(by_name) >= MAX_EXTENSION_COMMANDS:
                break
            by_name[cmd.command] = cmd.description or f"Custom /{cmd.command} command"

        for plugin in self.plugins:
            if plugin.register_commands is None:
                continue
            ok, items = await self._call_hook(
                plugin, "register_commands", plugin.register_commands, ctx
            )
            if not ok or items is None:
                continue
            if not isinstance(items, (list, tuple)):
                _record_error(
                    self.errors,
                    self._log_fn,
                    f"{plugin.name}.register_commands must return a list",
                )
                continue
            for item in items:
                if len(by_name) >= MAX_EXTENSION_COMMANDS:
                    break
                if isinstance(item, dict):
                    raw_cmd = str(item.get("command") or "")
                    desc = str(item.get("description") or "").strip()[:256]
                elif isinstance(item, (list, tuple)) and len(item) >= 2:
                    raw_cmd = str(item[0] or "")
                    desc = str(item[1] or "").strip()[:256]
                else:
                    continue
                valid = is_valid_command_name(raw_cmd)
                if not valid:
                    continue
                by_name[valid] = desc or f"Extension /{valid} command"
        return list(by_name.items())

    def match_declarative_command(self, text: str) -> tuple[DeclarativeCommand, str] | None:
        stripped = text.strip()
        if not stripped.startswith("/"):
            return None
        parts = stripped.split(None, 1)
        head = parts[0].split("@", 1)[0].lstrip("/").lower()
        args = parts[1].strip() if len(parts) > 1 else ""
        for cmd in self.declarative.commands:
            if cmd.command == head:
                return cmd, args
        return None

    def apply_declarative_command(
        self, cmd: DeclarativeCommand, args: str, event: dict[str, Any]
    ) -> tuple[str, Any]:
        original_text = str(event.get("text") or "")
        if cmd.mode == "local":
            return "reply", _safe_substitute(cmd.reply, args=args, text=original_text)

        updated = dict(event)
        if cmd.prompt_template:
            updated["text"] = _safe_substitute(
                cmd.prompt_template, args=args, text=original_text
            )
        elif cmd.prompt_prefix:
            suffix = args or original_text
            prefix = cmd.prompt_prefix.strip()
            updated["text"] = f"{prefix}\n\n{suffix}".strip() if suffix else prefix
        if cmd.thread_key:
            updated["thread_key"] = cmd.thread_key
        return "rewrite", updated

    async def run_inbound_hooks(
        self, ctx: ExtensionContext, event: dict[str, Any]
    ) -> tuple[str, Any]:
        current = dict(event)
        for plugin in self.plugins:
            if plugin.on_inbound is None:
                continue
            ok, result = await self._call_hook(
                plugin, "on_inbound", plugin.on_inbound, ctx, copy.deepcopy(current)
            )
            if not ok or result is None:
                continue
            if not isinstance(result, dict):
                _record_error(
                    self.errors,
                    self._log_fn,
                    f"{plugin.name}.on_inbound must return dict or None",
                )
                continue
            action = str(result.get("action") or "pass").strip().lower()
            if action == "pass":
                continue
            if action == "drop":
                return "drop", None
            if action == "reply":
                reply_text = str(result.get("text") or "")
                if not reply_text.strip():
                    return "drop", None
                return "reply", {
                    "text": reply_text,
                    "title": str(result.get("title") or ""),
                    "markdown": bool(result.get("markdown", True)),
                }
            if action == "rewrite":
                patch = result.get("event") if isinstance(result.get("event"), dict) else result
                if "text" in patch and patch["text"] is not None:
                    current["text"] = str(patch["text"])
                if "answer_text" in patch and patch["answer_text"] is not None:
                    current["answer_text"] = str(patch["answer_text"])
                if "thread_key" in patch:
                    tk = is_valid_thread_key(patch["thread_key"])
                    if tk is not None:
                        current["thread_key"] = tk
            else:
                _record_error(
                    self.errors,
                    self._log_fn,
                    f"{plugin.name}.on_inbound returned unknown action {action!r}",
                )
        return "forward", current

    def apply_declarative_outbound(self, payload: dict[str, Any]) -> dict[str, Any] | None:
        if not self.declarative.outbound_routes:
            return payload
        event = str(payload.get("event") or "").strip()
        text = str(payload.get("text") or "")
        title = str(payload.get("title") or "")
        thread_key = str(payload.get("thread_key") or "").strip()

        for route in self.declarative.outbound_routes:
            m = route.match
            if m.event and event not in m.event:
                continue
            if m.text_contains and m.text_contains not in text:
                continue
            if m.title_contains and m.title_contains not in title:
                continue
            if m.thread_key and m.thread_key != thread_key:
                continue
            if route.suppress:
                return None
            updated = dict(payload)
            if route.chat_id:
                updated["chat_id"] = route.chat_id
            if route.message_thread_id is not None:
                updated["message_thread_id"] = route.message_thread_id
            if route.title_prefix:
                updated["title"] = f"{route.title_prefix}{title}" if title else route.title_prefix.strip()
            return updated
        return payload

    async def run_outbound_hooks(
        self, ctx: ExtensionContext, payload: dict[str, Any]
    ) -> dict[str, Any] | None:
        current = dict(payload)
        for plugin in self.plugins:
            if plugin.on_outbound is None:
                continue
            ok, result = await self._call_hook(
                plugin, "on_outbound", plugin.on_outbound, ctx, copy.deepcopy(current)
            )
            if not ok or result is None:
                continue
            if not isinstance(result, dict):
                _record_error(
                    self.errors,
                    self._log_fn,
                    f"{plugin.name}.on_outbound must return dict or None",
                )
                continue
            if result.get("action") == "drop" or result.get("suppress") is True:
                return None
            current = result
        return current

    async def run_action_hooks(
        self, ctx: ExtensionContext, action_id: str, payload: dict[str, Any]
    ) -> dict[str, Any] | None:
        for plugin in self.plugins:
            if plugin.on_action is None:
                continue
            ok, result = await self._call_hook(
                plugin, "on_action", plugin.on_action, ctx, action_id, copy.deepcopy(payload)
            )
            if not ok or result is None:
                continue
            if isinstance(result, dict):
                return result
            _record_error(
                self.errors,
                self._log_fn,
                f"{plugin.name}.on_action must return dict or None",
            )
        return None
