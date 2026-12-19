#!/usr/bin/env python3
"""Official Meerai Hub Telegram connector server (`hub_v1` protocol)."""

from __future__ import annotations

import asyncio
import hashlib
import html
import hmac
import json
import os
import re
import signal
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from aiohttp import web
from telegram import Bot, BotCommand, InlineKeyboardButton, InlineKeyboardMarkup
from telegram.constants import ChatAction, ParseMode
from telegram.error import TelegramError
from telegram.request import HTTPXRequest

from extensions_runtime import (
    ExtensionContext,
    ExtensionManager,
    parse_message_thread_id,
)

PACK_VERSION = "1.0.0"
MAX_TEXT = 4096
MAX_CALLBACK_BYTES = 64
MAX_SENT_CACHE = 500
MAX_QUESTIONNAIRES = 200
DEFAULT_SUPPRESS_EVENTS = "completion"
TYPING_REFRESH_SECS = 4.0
TYPING_MAX_SECS = 300.0

EVENT_PREFIX = {
    "approval": "\U0001f510 Approval needed",
    "question": "\u2753 Question",
    "permission": "\U0001f6e1 Permission request",
    "failed_run": "\u26a0\ufe0f Run failed",
    "completion": "\u2705 Run completed",
    "reply": "\U0001f4ac Reply",
    "message": "\U0001f4e3 Message",
}

CALLBACK_PREFIX = {
    "approval": "ap",
    "question": "ap",
    "permission": "pm",
    "permission_request": "pm",
}

LOCAL_COMMANDS = {
    "/help": "help",
    "/start": "help",
    "/whoami": "whoami",
    "/ping": "ping",
}

BOT_COMMANDS = [
    BotCommand("help", "Show available commands"),
    BotCommand("ask", "Delegate to a worker: /ask <worker> <prompt>"),
    BotCommand("status", "Fleet and run summary"),
    BotCommand("tasks", "Open hub tasks"),
    BotCommand("workers", "Worker roster"),
    BotCommand("stop", "Cancel a run: /stop <run_id>"),
    BotCommand("whoami", "Show your chat_id and sender_id"),
    BotCommand("ping", "Liveness check"),
]

HELP_TEXT = (
    "<b>Meerai Hub bot</b>\n\n"
    "<b>Talk to the orchestrator</b> \u2014 send any plain message, or:\n"
    "\u2022 <code>/ask &lt;worker&gt; &lt;prompt&gt;</code> \u2014 delegate to a worker\n"
    "\u2022 <code>/status</code> \u2014 fleet and run summary\n"
    "\u2022 <code>/tasks</code> \u2014 open hub tasks\n"
    "\u2022 <code>/workers</code> \u2014 worker roster\n"
    "\u2022 <code>/stop &lt;run_id&gt;</code> \u2014 cancel a run\n\n"
    "<b>Local commands</b> (answered by the connector, no LLM cost):\n"
    "\u2022 <code>/help</code> \u2014 this message\n"
    "\u2022 <code>/whoami</code> \u2014 your chat_id and sender_id\n"
    "\u2022 <code>/ping</code> \u2014 liveness check\n\n"
    "Reply to an approval or question card to answer it with text."
)

DECISION_LABEL = {
    "accept": "\u2705 Approved",
    "accept_session": "\u2705 Approved (session)",
    "decline": "\u274c Declined",
    "grant": "\U0001f513 Granted",
    "deny": "\U0001f512 Denied",
}


def log(message: str) -> None:
    print(f"[telegram-connector] {message}", file=sys.stderr, flush=True)


def load_config(raw: str | None = None) -> dict[str, Any]:
    raw_str = (raw if raw is not None else os.environ.get("MEERAI_CONFIG_JSON", "")).strip()
    flat: dict[str, Any] = {}
    if not raw_str:
        return flat
    try:
        data = json.loads(raw_str)
    except Exception as exc:  # noqa: BLE001
        log(f"invalid MEERAI_CONFIG_JSON: {exc}")
        return flat
    if not isinstance(data, dict):
        return flat
    for key, value in data.items():
        if isinstance(value, dict):
            for inner_key, inner_value in value.items():
                flat.setdefault(str(inner_key), inner_value)
        else:
            flat.setdefault(str(key), value)
    return flat


def resolve_token(cfg: dict[str, Any]) -> tuple[str | None, str | None]:
    for key in ("TELEGRAM_BOT_TOKEN", "telegram_bot_token", "bot_token"):
        value = os.environ.get(key) or cfg.get(key)
        if value:
            return str(value).strip(), key
    return None, None


def id_set(value: Any) -> set[str]:
    if not value:
        return set()
    if isinstance(value, (list, tuple, set)):
        return {str(v).strip() for v in value if str(v).strip()}
    return {part.strip() for part in str(value).split(",") if part.strip()}


def escape_html(text: str) -> str:
    return html.escape(text, quote=False)


def short_id(item_id: str) -> str:
    if len(item_id.encode("utf-8")) <= 24:
        return item_id
    return hashlib.sha1(item_id.encode("utf-8")).hexdigest()[:16]


def callback_data(prefix: str, item_id: str, action_id: str) -> str:
    prefix = prefix or "ap"
    sid = short_id(item_id)
    raw = f"{prefix}:{sid}:{action_id}"
    if len(raw.encode("utf-8")) <= MAX_CALLBACK_BYTES:
        return raw
    keep = MAX_CALLBACK_BYTES - len(prefix.encode("utf-8")) - len(action_id.encode("utf-8")) - 2
    return f"{prefix}:{sid[: max(keep, 1)]}:{action_id}"


def action_callback(payload: dict[str, Any], action: dict[str, Any], action_id: str) -> str:
    provided = str(action.get("callback") or "").strip()
    if provided:
        return provided
    event = str(payload.get("event") or "").strip()
    prefix = CALLBACK_PREFIX.get(event, "ap")
    item_id = str(payload.get("item_id") or payload.get("thread_key") or "").strip()
    return callback_data(prefix, item_id, action_id)


def _norm(text: str) -> str:
    return " ".join(text.split()).strip().lower()


def _strip_duplicate(text: str, title: str) -> str:
    if not text:
        return ""
    if _norm(text) == _norm(title):
        return ""
    head, sep, tail = text.partition("\n")
    if sep and _norm(head) == _norm(title):
        return tail.strip()
    for marker in (":", " \u2014 ", " - "):
        if text.startswith(title + marker):
            return text[len(title) + len(marker) :].strip()
    return text


_FENCE_RE = re.compile(r"^ {0,3}```(.*)$")
_HEADING_RE = re.compile(r"^ {0,3}#{1,6}\s+(.+?)\s*#*\s*$")
_HR_RE = re.compile(r"^ {0,3}([-*_])(?:\s*\1){2,}\s*$")
_BULLET_RE = re.compile(r"^([ \t]{0,6})[-*+] +(.*)$")
_TABLE_SEP_RE = re.compile(r"^\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)+\|?\s*$")
_INLINE_CODE_RE = re.compile(r"`([^`\n]+)`")
_LINK_RE = re.compile(r"\[([^\]]+)\]\(((?:https?://|mailto:|tg://)[^)\s]+)\)")
_BOLD_STAR_RE = re.compile(r"\*\*(?=\S)(.+?)(?<=\S)\*\*")
_BOLD_UNDER_RE = re.compile(r"(?<!\w)__(?=\S)(.+?)(?<=\S)__(?!\w)")
_STRIKE_RE = re.compile(r"~~(?=\S)(.+?)(?<=\S)~~")
_ITALIC_STAR_RE = re.compile(r"(?<!\*)\*(?=\S)(?!\*)(.+?)(?<=\S)\*(?!\*)")
_ITALIC_UNDER_RE = re.compile(r"(?<!\w)_(?=\S)(.+?)(?<=\S)_(?!\w)")


def _apply_emphasis(escaped_text: str) -> str:
    text = _BOLD_STAR_RE.sub(r"<b>\1</b>", escaped_text)
    text = _BOLD_UNDER_RE.sub(r"<b>\1</b>", text)
    text = _STRIKE_RE.sub(r"<s>\1</s>", text)
    text = _ITALIC_STAR_RE.sub(r"<i>\1</i>", text)
    text = _ITALIC_UNDER_RE.sub(r"<i>\1</i>", text)
    return text


def render_inline(text: str) -> str:
    cleaned = text.replace("\x00", "")
    placeholders: list[str] = []

    def _stash_code(match: re.Match[str]) -> str:
        idx = len(placeholders)
        placeholders.append(f"<code>{escape_html(match.group(1))}</code>")
        return f"\x00P{idx}\x00"

    def _stash_link(match: re.Match[str]) -> str:
        idx = len(placeholders)
        label = _apply_emphasis(escape_html(match.group(1)))
        url = html.escape(match.group(2), quote=True)
        placeholders.append(f'<a href="{url}">{label}</a>')
        return f"\x00P{idx}\x00"

    staged = _INLINE_CODE_RE.sub(_stash_code, cleaned)
    staged = _LINK_RE.sub(_stash_link, staged)
    rendered = _apply_emphasis(escape_html(staged))
    for idx, replacement in enumerate(placeholders):
        rendered = rendered.replace(f"\x00P{idx}\x00", replacement)
    return rendered


def _strip_table_cell_markdown(cell: str) -> str:
    text = cell.strip()
    text = _LINK_RE.sub(r"\1", text)
    text = _INLINE_CODE_RE.sub(r"\1", text)
    text = _BOLD_STAR_RE.sub(r"\1", text)
    text = _BOLD_UNDER_RE.sub(r"\1", text)
    text = _STRIKE_RE.sub(r"\1", text)
    text = _ITALIC_STAR_RE.sub(r"\1", text)
    text = _ITALIC_UNDER_RE.sub(r"\1", text)
    return " ".join(text.split())


def _parse_table_row(line: str) -> list[str]:
    stripped = line.strip()
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    return [_strip_table_cell_markdown(part) for part in stripped.split("|")]


def _format_table_block(rows: list[list[str]]) -> str:
    col_count = max(len(r) for r in rows)
    normalized = [r + [""] * (col_count - len(r)) for r in rows]
    widths = [max(len(r[col]) for r in normalized) for col in range(col_count)]
    lines: list[str] = []
    for idx, row in enumerate(normalized):
        lines.append(
            " | ".join(cell.ljust(widths[col]) for col, cell in enumerate(row)).rstrip()
        )
        if idx == 0 and len(normalized) > 1:
            lines.append("-+-".join("-" * max(w, 1) for w in widths))
    return f"<pre>{escape_html(chr(10).join(lines))}</pre>"


def render_markdown_blocks(text: str) -> list[str]:
    lines = text.splitlines()
    blocks: list[str] = []
    i = 0
    n = len(lines)

    while i < n:
        line = lines[i]
        if not line.strip():
            i += 1
            continue

        if _FENCE_RE.match(line):
            i += 1
            code_lines: list[str] = []
            while i < n and not _FENCE_RE.match(lines[i]):
                code_lines.append(lines[i])
                i += 1
            if i < n:
                i += 1
            code_body = escape_html("\n".join(code_lines))
            blocks.append(f"<pre><code>{code_body}</code></pre>")
            continue

        if (
            i + 1 < n
            and "|" in line
            and _TABLE_SEP_RE.match(lines[i + 1].strip())
        ):
            rows = [_parse_table_row(line)]
            i += 2
            while i < n and "|" in lines[i] and lines[i].strip():
                rows.append(_parse_table_row(lines[i]))
                i += 1
            blocks.append(_format_table_block(rows))
            continue

        if line.lstrip().startswith(">"):
            quote_lines: list[str] = []
            while i < n and lines[i].lstrip().startswith(">"):
                stripped = lines[i].lstrip()[1:]
                if stripped.startswith(" "):
                    stripped = stripped[1:]
                quote_lines.append(render_inline(stripped))
                i += 1
            blocks.append(f"<blockquote>{chr(10).join(quote_lines)}</blockquote>")
            continue

        para_lines: list[str] = []
        while i < n:
            cur = lines[i]
            if not cur.strip():
                break
            if _FENCE_RE.match(cur):
                break
            if cur.lstrip().startswith(">"):
                break
            if i + 1 < n and "|" in cur and _TABLE_SEP_RE.match(lines[i + 1].strip()):
                break
            heading = _HEADING_RE.match(cur)
            if heading:
                para_lines.append(f"<b>{render_inline(heading.group(1))}</b>")
                i += 1
                continue
            if _HR_RE.match(cur):
                para_lines.append("\u2500\u2500\u2500")
                i += 1
                continue
            bullet = _BULLET_RE.match(cur)
            if bullet:
                para_lines.append(f"{bullet.group(1)}\u2022 {render_inline(bullet.group(2))}")
                i += 1
                continue
            para_lines.append(render_inline(cur))
            i += 1
        if para_lines:
            blocks.append("\n".join(para_lines))

    return blocks


def render_markdown_to_html(text: str) -> str:
    return "\n\n".join(render_markdown_blocks(text))


def build_blocks(payload: dict[str, Any]) -> list[str]:
    raw_title = str(payload.get("title") or "").strip()
    text = str(payload.get("text") or "").strip()
    detail = str(payload.get("detail") or "").strip()
    event = str(payload.get("event") or "").strip()
    use_markdown = bool(payload.get("markdown", True))

    title = raw_title or EVENT_PREFIX.get(event, "Meerai Hub")
    body = _strip_duplicate(text, title)
    note = _strip_duplicate(detail, title)
    if note and body and _norm(note) == _norm(body):
        note = ""

    blocks: list[str] = []
    skip_title = (
        event in ("reply", "message")
        and (not raw_title or raw_title.lower() == event)
        and bool(body)
    )
    if not skip_title:
        blocks.append(f"<b>{escape_html(title)}</b>")
    if body:
        if use_markdown:
            blocks.extend(render_markdown_blocks(body))
        else:
            blocks.append(escape_html(body))
    if note:
        rendered_note = render_markdown_to_html(note) if use_markdown else escape_html(note)
        if rendered_note:
            blocks.append(f"\u2500\u2500\u2500\n<i>{rendered_note}</i>")
    return blocks


def build_text(payload: dict[str, Any]) -> str:
    return "\n\n".join(build_blocks(payload))


def _split_pre_block(block: str, limit: int) -> list[str]:
    has_code = block.startswith("<pre><code>") and block.endswith("</code></pre>")
    open_tag = "<pre><code>" if has_code else "<pre>"
    close_tag = "</code></pre>" if has_code else "</pre>"
    inner = block[len(open_tag) : len(block) - len(close_tag)]
    inner_limit = max(64, limit - len(open_tag) - len(close_tag))
    pieces = split_chunks(inner, limit=inner_limit)
    return [f"{open_tag}{piece}{close_tag}" for piece in pieces]


def split_html_blocks(blocks: list[str], limit: int = MAX_TEXT) -> list[str]:
    if not blocks:
        return [""]
    chunks: list[str] = []
    current = ""
    for block in blocks:
        if len(block) > limit:
            if current:
                chunks.append(current)
                current = ""
            if block.startswith("<pre>"):
                chunks.extend(_split_pre_block(block, limit))
            else:
                chunks.extend(split_chunks(block, limit=limit))
            continue
        candidate = block if not current else f"{current}\n\n{block}"
        if len(candidate) <= limit:
            current = candidate
        else:
            if current:
                chunks.append(current)
            current = block
    if current:
        chunks.append(current)
    return chunks or [""]


def split_chunks(text: str, limit: int = MAX_TEXT) -> list[str]:
    if len(text) <= limit:
        return [text]
    chunks: list[str] = []
    remaining = text
    while len(remaining) > limit:
        cut = remaining.rfind("\n", 0, limit)
        if cut < limit // 2:
            cut = limit
        chunks.append(remaining[:cut].rstrip())
        remaining = remaining[cut:].lstrip("\n")
    if remaining:
        chunks.append(remaining)
    return chunks


def truncate(text: str, limit: int = MAX_TEXT) -> str:
    if len(text) <= limit:
        return text
    return text[: limit - 1] + "\u2026"


def extract_questionnaire(payload: dict[str, Any]) -> list[dict[str, Any]]:
    if str(payload.get("event") or "").strip() != "question":
        return []
    actions = payload.get("actions") or []
    if isinstance(actions, list) and actions:
        return []
    raw_list = payload.get("questions")
    items: list[Any]
    if isinstance(raw_list, list) and raw_list:
        items = raw_list
    elif isinstance(payload.get("question"), dict):
        items = [payload["question"]]
    else:
        return []

    questions: list[dict[str, Any]] = []
    for idx, raw in enumerate(items):
        if not isinstance(raw, dict):
            continue
        header = str(raw.get("header") or "").strip() or f"Q{idx + 1}"
        prompt = str(raw.get("prompt") or raw.get("question") or "").strip()
        raw_opts = raw.get("options") or []
        options: list[str] = []
        if isinstance(raw_opts, list):
            for opt in raw_opts:
                if isinstance(opt, dict):
                    label = str(opt.get("label") or opt.get("value") or opt.get("id") or "").strip()
                else:
                    label = str(opt).strip()
                if label:
                    options.append(label)
        questions.append(
            {
                "header": header,
                "prompt": prompt,
                "options": options,
                "multi_select": bool(raw.get("multi_select") or raw.get("multiple")),
            }
        )
    return questions


@dataclass
class QuestionnaireState:
    item_id: str
    chat_id: str
    message_id: str
    workspace_name: str
    title: str
    questions: list[dict[str, Any]]
    current: int = 0
    selections: dict[int, list[str]] = field(default_factory=dict)
    awaiting_custom: int | None = None

    def to_answers(self) -> list[dict[str, Any]]:
        result: list[dict[str, Any]] = []
        for idx, q in enumerate(self.questions):
            chosen = [str(v).strip() for v in self.selections.get(idx, []) if str(v).strip()]
            if chosen:
                result.append({"header": q["header"], "selected": chosen})
        return result


def render_questionnaire_card(qs: QuestionnaireState) -> tuple[str, InlineKeyboardMarkup]:
    total = len(qs.questions)
    idx = max(0, min(qs.current, total - 1))
    q = qs.questions[idx]
    selected = qs.selections.get(idx, [])
    options: list[str] = q["options"]
    multi = bool(q["multi_select"])
    awaiting_custom = qs.awaiting_custom == idx

    lines: list[str] = []
    heading = qs.title or f"Question {qs.item_id}"
    lines.append(f"<b>{escape_html(heading)}</b>")
    if qs.workspace_name:
        lines.append(f"Workspace: <code>{escape_html(qs.workspace_name)}</code>")
    if total > 1:
        lines.append(f"<i>Question {idx + 1} of {total}</i>")
    lines.append("")
    lines.append(f"<b>{escape_html(q['header'])}</b>")
    if q["prompt"]:
        lines.append(escape_html(q["prompt"]))
    if awaiting_custom or not options:
        lines.append("")
        lines.append("<i>Reply to this message with your custom answer.</i>")
    elif multi:
        lines.append("")
        lines.append("<i>Select one or more options, then tap Next/Submit.</i>")
    if selected and not awaiting_custom:
        lines.append("")
        lines.append("Selected: " + escape_html(", ".join(selected)))

    rows: list[list[InlineKeyboardButton]] = []
    if not awaiting_custom and options:
        op = "t" if multi else "s"
        for oidx, label in enumerate(options):
            if multi:
                prefix = "\u2705 " if label in selected else "\u2610 "
            else:
                prefix = "\u2713 " if label in selected else ""
            cb = f"q:{qs.item_id}:{op}:{idx}:{oidx}"
            if len(cb.encode("utf-8")) > MAX_CALLBACK_BYTES:
                continue
            rows.append([InlineKeyboardButton(text=f"{prefix}{label}"[:64], callback_data=cb)])
        rows.append(
            [
                InlineKeyboardButton(
                    text="\u270f\ufe0f Other (reply)",
                    callback_data=f"q:{qs.item_id}:c:{idx}",
                )
            ]
        )

    nav: list[InlineKeyboardButton] = []
    if idx > 0:
        nav.append(
            InlineKeyboardButton(
                text="\u2b05\ufe0f Back",
                callback_data=f"q:{qs.item_id}:b:{idx}",
            )
        )
    if multi and not awaiting_custom:
        next_label = "\u2705 Submit" if idx == total - 1 else "Next \u27a1\ufe0f"
        nav.append(
            InlineKeyboardButton(
                text=next_label,
                callback_data=f"q:{qs.item_id}:n:{idx}",
            )
        )
    if nav:
        rows.append(nav)

    return truncate("\n".join(lines)), InlineKeyboardMarkup(rows)


def render_questionnaire_summary(qs: QuestionnaireState, who: str) -> str:
    heading = qs.title or f"Question {qs.item_id}"
    lines = [f"<b>{escape_html(heading)}</b>"]
    for idx, q in enumerate(qs.questions):
        chosen = qs.selections.get(idx, [])
        val = ", ".join(chosen) if chosen else "(skipped)"
        lines.append(f"\u2022 <b>{escape_html(q['header'])}</b>: {escape_html(val)}")
    suffix = f"\u2705 Answered by {escape_html(who)}" if who else "\u2705 Answered"
    lines.append("")
    lines.append(suffix)
    return truncate("\n".join(lines))


def build_keyboard(payload: dict[str, Any]) -> InlineKeyboardMarkup | None:
    rows: list[list[InlineKeyboardButton]] = []

    actions = payload.get("actions") or []
    if isinstance(actions, list) and actions:
        row: list[InlineKeyboardButton] = []
        for action in actions:
            if not isinstance(action, dict):
                continue
            action_id = str(action.get("id") or "").strip()
            label = str(action.get("label") or action_id).strip()
            if not action_id:
                continue
            row.append(
                InlineKeyboardButton(
                    text=label[:64],
                    callback_data=action_callback(payload, action, action_id),
                )
            )
            if len(row) == 2:
                rows.append(row)
                row = []
        if row:
            rows.append(row)

    question = payload.get("question")
    if not rows and isinstance(question, dict):
        options = question.get("options") or []
        row = []
        for index, option in enumerate(options):
            if isinstance(option, dict):
                option_id = str(option.get("id") or option.get("value") or index)
                label = str(option.get("label") or option_id)
            else:
                option_id = str(index)
                label = str(option)
            row.append(
                InlineKeyboardButton(
                    text=label[:64],
                    callback_data=action_callback(payload, {}, option_id),
                )
            )
            if len(row) == 2:
                rows.append(row)
                row = []
        if row:
            rows.append(row)

    return InlineKeyboardMarkup(rows) if rows else None


def sender_name(user: Any) -> str:
    if user is None:
        return ""
    if isinstance(user, dict):
        first = user.get("first_name")
        last = user.get("last_name")
        username = user.get("username")
    else:
        first = getattr(user, "first_name", None)
        last = getattr(user, "last_name", None)
        username = getattr(user, "username", None)
    parts = [part for part in (first, last) if part]
    name = " ".join(parts).strip()
    return name or str(username or "")


@dataclass
class ConnectorState:
    config: dict[str, Any]
    token: str | None
    token_source: str | None
    expected_auth: str
    bot: Bot | None = None
    owns_bot: bool = False
    offset: int | None = None
    last_error: str | None = None
    last_poll_at: float | None = None
    bot_username: str | None = None
    sent_count: int = 0
    received_count: int = 0
    sent: dict[tuple[str, str], str] = field(default_factory=dict)
    sent_order: list[tuple[str, str]] = field(default_factory=list)
    meta: dict[tuple[str, str], dict[str, Any]] = field(default_factory=dict)
    questionnaires: dict[str, QuestionnaireState] = field(default_factory=dict)
    questionnaire_order: list[str] = field(default_factory=list)
    extensions: ExtensionManager | None = None

    def default_chat_id(self) -> str:
        value = self.config.get("chat_id") or os.environ.get("TELEGRAM_CHAT_ID") or ""
        return str(value).strip()

    def suppressed_events(self) -> set[str]:
        raw = self.config.get("suppress_events")
        if raw is None:
            raw = DEFAULT_SUPPRESS_EVENTS
        return id_set(raw)

    def is_allowed(self, chat_id: str, sender_id: str) -> bool:
        chats = id_set(self.config.get("allowed_chats"))
        senders = id_set(self.config.get("allowed_senders"))
        if not chats and not senders:
            default = self.default_chat_id()
            return bool(default) and chat_id == default
        if chats and chat_id in chats:
            return True
        if senders and sender_id in senders:
            return True
        return False

    def remember(
        self, chat_id: str, message_id: str, text: str, meta: dict[str, Any] | None = None
    ) -> None:
        key = (chat_id, message_id)
        if key not in self.sent:
            self.sent_order.append(key)
        self.sent[key] = text
        if meta:
            self.meta[key] = meta
        while len(self.sent_order) > MAX_SENT_CACHE:
            old = self.sent_order.pop(0)
            self.sent.pop(old, None)
            self.meta.pop(old, None)

    def recall(self, chat_id: str, message_id: str) -> str | None:
        return self.sent.get((chat_id, message_id))

    def recall_meta(self, chat_id: str, message_id: str) -> dict[str, Any] | None:
        return self.meta.get((chat_id, message_id))

    def note_decision(self, chat_id: str, message_id: str, label: str) -> None:
        meta = self.meta.get((chat_id, message_id))
        if meta is not None:
            meta["decision_label"] = label

    def remember_questionnaire(self, qs: QuestionnaireState) -> None:
        if qs.item_id not in self.questionnaires:
            self.questionnaire_order.append(qs.item_id)
        self.questionnaires[qs.item_id] = qs
        while len(self.questionnaire_order) > MAX_QUESTIONNAIRES:
            old = self.questionnaire_order.pop(0)
            self.questionnaires.pop(old, None)

    def get_questionnaire(self, item_id: str) -> QuestionnaireState | None:
        return self.questionnaires.get(item_id)

    def pop_questionnaire(self, item_id: str) -> QuestionnaireState | None:
        qs = self.questionnaires.pop(item_id, None)
        if item_id in self.questionnaire_order:
            self.questionnaire_order.remove(item_id)
        return qs

    def ui_payload(self) -> dict[str, Any]:
        if not self.token and self.bot is None:
            bot_status = {"label": "Token missing", "tone": "warning"}
        elif self.last_error:
            bot_status = {"label": "Error", "tone": "error"}
        else:
            bot_status = {"label": "Connected", "tone": "success"}

        ext_summary = self.extensions.summary_label() if self.extensions is not None else "none"
        ext_errors = list(self.extensions.errors) if self.extensions is not None else []
        fields = {
            "bot_username": f"@{self.bot_username}" if self.bot_username else "unknown",
            "pack_version": f"v{PACK_VERSION}",
            "extensions": ext_summary,
            "last_error": self.last_error or "none",
            "last_poll": (
                time.strftime("%H:%M:%S", time.localtime(self.last_poll_at))
                if self.last_poll_at
                else "never"
            ),
        }
        if ext_errors:
            fields["extension_errors"] = "; ".join(ext_errors)

        return {
            "fields": fields,
            "statuses": {"bot": bot_status},
            "stats": {
                "counts": [
                    {"label": "Sent", "value": str(self.sent_count)},
                    {"label": "Received", "value": str(self.received_count)},
                ]
            },
        }


class ConnectorService:
    def __init__(
        self,
        state: ConnectorState,
        *,
        extensions: ExtensionManager | None = None,
        typing_refresh_secs: float = TYPING_REFRESH_SECS,
        typing_max_secs: float = TYPING_MAX_SECS,
    ) -> None:
        self.state = state
        self.extensions = extensions or ExtensionManager(Path(__file__).resolve().parent, log)
        self.state.extensions = self.extensions
        self.typing_refresh_secs = max(0.05, float(typing_refresh_secs))
        self.typing_max_secs = max(self.typing_refresh_secs, float(typing_max_secs))
        self._typing_tasks: dict[str, asyncio.Task[None]] = {}

    def extension_context(self) -> ExtensionContext:
        async def _send_from_ext(
            *,
            text: str,
            chat_id: str | None = None,
            title: str = "",
            markdown: bool = True,
            message_thread_id: int | None = None,
        ) -> dict[str, Any]:
            payload: dict[str, Any] = {
                "event": "extension",
                "text": text,
                "title": title,
                "markdown": markdown,
            }
            if chat_id:
                payload["chat_id"] = chat_id
            if message_thread_id is not None:
                payload["message_thread_id"] = message_thread_id
            return await self._deliver_message(payload)

        async def _send_typing_from_ext(chat_id: str) -> None:
            if not chat_id or self.state.bot is None:
                return
            await self.state.bot.send_chat_action(
                chat_id=chat_id,
                action=ChatAction.TYPING,
                read_timeout=10,
                connect_timeout=10,
            )

        return ExtensionContext(
            connector_id=os.environ.get("MEERAI_CONNECTOR_ID", "telegram").strip() or "telegram",
            workspace=os.environ.get("MEERAI_WORKSPACE", "").strip(),
            default_chat_id=self.state.default_chat_id(),
            config=self.state.config,
            log_fn=log,
            is_allowed_fn=self.state.is_allowed,
            send_message_fn=_send_from_ext,
            send_typing_fn=_send_typing_from_ext,
        )

    def effective_suppressed_events(self) -> set[str]:
        return self.state.suppressed_events() | self.extensions.extra_suppressed_events()

    async def merged_extension_commands(self) -> list[tuple[str, str]]:
        return await self.extensions.collect_commands(self.extension_context())

    def require_bot(self) -> Bot:
        if self.state.bot is None:
            raise RuntimeError("TELEGRAM_BOT_TOKEN is not configured")
        return self.state.bot

    def start_typing(self, chat_id: str) -> None:
        if not chat_id or self.state.bot is None:
            return
        self.stop_typing(chat_id)
        bot = self.state.bot

        async def _loop() -> None:
            started = time.monotonic()
            current = asyncio.current_task()
            try:
                while time.monotonic() - started < self.typing_max_secs:
                    try:
                        await bot.send_chat_action(
                            chat_id=chat_id,
                            action=ChatAction.TYPING,
                            read_timeout=10,
                            connect_timeout=10,
                        )
                    except TelegramError as exc:
                        log(f"sendChatAction failed: {exc}")
                        break
                    await asyncio.sleep(self.typing_refresh_secs)
            except asyncio.CancelledError:
                pass
            finally:
                if current is not None and self._typing_tasks.get(chat_id) is current:
                    self._typing_tasks.pop(chat_id, None)

        self._typing_tasks[chat_id] = asyncio.create_task(_loop())

    def stop_typing(self, chat_id: str) -> None:
        task = self._typing_tasks.pop(chat_id, None)
        if task is not None and not task.done():
            task.cancel()

    def stop_all_typing(self) -> None:
        for task in list(self._typing_tasks.values()):
            if not task.done():
                task.cancel()
        self._typing_tasks.clear()

    async def probe_bot(self) -> None:
        if self.state.bot is None:
            return
        try:
            me = await self.state.bot.get_me(read_timeout=10, connect_timeout=10)
            self.state.bot_username = getattr(me, "username", None)
            self.state.last_error = None
        except TelegramError as exc:
            self.state.last_error = str(exc)
            log(f"getMe failed: {exc}")

    async def register_commands(self) -> None:
        if self.state.bot is None:
            return
        try:
            commands = list(BOT_COMMANDS)
            seen = {cmd.command for cmd in commands}
            for name, desc in await self.merged_extension_commands():
                if name in seen or len(commands) >= 100:
                    continue
                seen.add(name)
                commands.append(BotCommand(name, desc[:256] or f"Custom /{name} command"))
            await self.state.bot.set_my_commands(commands, read_timeout=10, connect_timeout=10)
            log(f"registered {len(commands)} bot commands")
        except TelegramError as exc:
            log(f"setMyCommands failed: {exc}")

    async def send_message(self, payload: dict[str, Any]) -> dict[str, Any]:
        self.require_bot()
        event = str(payload.get("event") or "").strip()
        if event and event in self.effective_suppressed_events():
            log(f"suppressed {event} notification")
            return {"ok": True, "suppressed": True, "event": event}

        routed = self.extensions.apply_declarative_outbound(payload)
        if routed is None:
            log(f"outbound route suppressed {event or 'message'}")
            return {"ok": True, "suppressed": True, "event": event}

        hooked = await self.extensions.run_outbound_hooks(self.extension_context(), routed)
        if hooked is None:
            log(f"extension suppressed {event or 'message'}")
            return {"ok": True, "suppressed": True, "event": event}

        return await self._deliver_message(hooked)

    async def _deliver_message(self, payload: dict[str, Any]) -> dict[str, Any]:
        bot = self.require_bot()
        chat_id = str(payload.get("chat_id") or "").strip() or self.state.default_chat_id()
        if not chat_id:
            raise RuntimeError(
                "no chat_id: set the connector 'chat_id' config or send /whoami to the bot"
            )
        event = str(payload.get("event") or "").strip()
        thread_id = parse_message_thread_id(payload.get("message_thread_id"))
        item_id = str(payload.get("item_id") or "").strip()
        questionnaire_items = extract_questionnaire(payload) if item_id else []

        self.stop_typing(chat_id)
        if questionnaire_items:
            qs = QuestionnaireState(
                item_id=item_id,
                chat_id=chat_id,
                message_id="",
                workspace_name=str(payload.get("workspace_name") or "").strip(),
                title=str(payload.get("title") or "").strip(),
                questions=questionnaire_items,
            )
            card_text, card_markup = render_questionnaire_card(qs)
            kwargs: dict[str, Any] = {
                "chat_id": chat_id,
                "text": card_text,
                "parse_mode": ParseMode.HTML,
                "disable_web_page_preview": True,
                "reply_markup": card_markup,
            }
            if thread_id is not None:
                kwargs["message_thread_id"] = thread_id
            sent = await bot.send_message(**kwargs)
            last_message_id = str(sent.message_id)
            qs.message_id = last_message_id
            self.state.remember_questionnaire(qs)
            self.state.remember(
                chat_id,
                last_message_id,
                card_text,
                {
                    "item_id": item_id,
                    "thread_key": str(payload.get("thread_key") or "").strip(),
                    "event": event,
                },
            )
            self.state.sent_count += 1
            self.state.last_error = None
            return {"ok": True, "chat_id": chat_id, "message_id": last_message_id}

        chunks = split_html_blocks(build_blocks(payload))
        keyboard = build_keyboard(payload)
        last_message_id = ""
        for idx, chunk in enumerate(chunks):
            markup = keyboard if idx == len(chunks) - 1 else None
            kwargs: dict[str, Any] = {
                "chat_id": chat_id,
                "text": chunk,
                "parse_mode": ParseMode.HTML,
                "disable_web_page_preview": True,
                "reply_markup": markup,
            }
            if thread_id is not None:
                kwargs["message_thread_id"] = thread_id
            try:
                sent = await bot.send_message(**kwargs)
            except TelegramError as exc:
                err_lower = str(exc).lower()
                if "parse entities" not in err_lower and "can't find end" not in err_lower:
                    raise
                log(f"HTML send failed ({exc}); retrying as plain text")
                plain = html.unescape(re.sub(r"<[^>]+>", "", chunk))
                plain_kwargs: dict[str, Any] = {
                    "chat_id": chat_id,
                    "text": truncate(plain),
                    "disable_web_page_preview": True,
                    "reply_markup": markup,
                }
                if thread_id is not None:
                    plain_kwargs["message_thread_id"] = thread_id
                sent = await bot.send_message(**plain_kwargs)
            last_message_id = str(sent.message_id)
            if idx == len(chunks) - 1:
                self.state.remember(
                    chat_id,
                    last_message_id,
                    chunk,
                    {
                        "item_id": str(payload.get("item_id") or "").strip(),
                        "thread_key": str(payload.get("thread_key") or "").strip(),
                        "event": event,
                    },
                )
        self.state.sent_count += 1
        self.state.last_error = None
        return {"ok": True, "chat_id": chat_id, "message_id": last_message_id}

    async def resolve_message(self, payload: dict[str, Any]) -> dict[str, Any]:
        if self.state.bot is None:
            return {"ok": True, "detail": "bot not configured"}
        chat_id = str(payload.get("chat_id") or "").strip() or self.state.default_chat_id()
        if chat_id:
            self.stop_typing(chat_id)
        message_id = str(payload.get("external_message_id") or "").strip()
        item_id = str(payload.get("item_id") or "").strip()
        if item_id:
            self.state.pop_questionnaire(item_id)
        status = str(payload.get("status") or "resolved").strip()
        if not chat_id or not message_id:
            return {"ok": True, "detail": "nothing to update"}

        original = self.state.recall(chat_id, message_id)
        meta = self.state.recall_meta(chat_id, message_id) or {}
        label = meta.get("decision_label") or escape_html(status)
        try:
            if original:
                await self.state.bot.edit_message_text(
                    chat_id=chat_id,
                    message_id=int(message_id),
                    text=truncate(f"{original}\n\n\u2014 {label}"),
                    parse_mode=ParseMode.HTML,
                    disable_web_page_preview=True,
                    reply_markup=InlineKeyboardMarkup([]),
                )
            else:
                await self.state.bot.edit_message_reply_markup(
                    chat_id=chat_id,
                    message_id=int(message_id),
                    reply_markup=InlineKeyboardMarkup([]),
                )
        except TelegramError as exc:
            log(f"resolve edit skipped: {exc}")
            return {"ok": True, "detail": str(exc)}
        return {"ok": True}

    async def run_action(self, payload: dict[str, Any]) -> dict[str, Any]:
        action_id = str(payload.get("action_id") or "").strip()
        if action_id == "reload_extensions":
            self.extensions.reload()
            await self.register_commands()
            return {
                "ok": True,
                "detail": f"extensions reloaded ({self.extensions.summary_label()})",
                "ui": self.state.ui_payload(),
            }
        if action_id not in ("send_test", "send_test_approval"):
            ext_result = await self.extensions.run_action_hooks(
                self.extension_context(), action_id, payload
            )
            if ext_result is not None:
                if "ui" not in ext_result:
                    ext_result = {**ext_result, "ui": self.state.ui_payload()}
                return ext_result
            return {"ok": False, "error": f"unknown action {action_id or '(empty)'}"}
        chat_id = self.state.default_chat_id()
        if not chat_id:
            return {
                "ok": False,
                "error": "no chat_id: set the connector 'chat_id' config or send /whoami to the bot",
            }
        if action_id == "send_test_approval":
            message = {
                "event": "approval",
                "item_id": "connector-selftest",
                "title": "Approval needed (self-test)",
                "text": (
                    "Tap a button to verify the round-trip back to the Hub. "
                    "The Hub will reject this fake item id \u2014 that rejection proves your tap arrived."
                ),
                "chat_id": chat_id,
                "actions": [
                    {"id": "accept", "label": "Approve", "decision": "accept"},
                    {"id": "accept_session", "label": "Approve (session)", "decision": "accept_session"},
                    {"id": "decline", "label": "Decline", "decision": "decline"},
                ],
            }
        else:
            message = {
                "event": "reply",
                "title": "Meerai Hub test",
                "text": "Test message from the official Meerai Hub Telegram connector.",
                "chat_id": chat_id,
            }
        try:
            result = await self.send_message(message)
        except (TelegramError, RuntimeError) as exc:
            self.state.last_error = str(exc)
            return {"ok": False, "error": str(exc)}
        return {
            "ok": True,
            "detail": f"test message sent to chat {result.get('chat_id')}",
            "ui": self.state.ui_payload(),
        }

    async def reply_text(self, chat_id: str, text: str) -> None:
        if not chat_id or self.state.bot is None:
            return
        try:
            await self.state.bot.send_message(
                chat_id=chat_id,
                text=truncate(text),
                parse_mode=ParseMode.HTML,
                disable_web_page_preview=True,
            )
        except TelegramError as exc:
            log(f"local reply failed: {exc}")

    async def build_help_text(self) -> str:
        ext_cmds = await self.merged_extension_commands()
        builtin_names = {cmd.command for cmd in BOT_COMMANDS}
        extra = [
            f"\u2022 <code>/{escape_html(name)}</code> \u2014 {escape_html(desc)}"
            for name, desc in ext_cmds
            if name not in builtin_names
        ]
        if not extra:
            return HELP_TEXT
        return f"{HELP_TEXT}\n\n<b>Extension commands:</b>\n" + "\n".join(extra)

    async def handle_local_command(self, event: dict[str, Any]) -> bool:
        text = str(event.get("text") or "").strip()
        if not text.startswith("/"):
            return False
        command = text.split()[0].split("@")[0].lower()
        kind = LOCAL_COMMANDS.get(command)
        if not kind:
            return False

        chat_id = str(event.get("chat_id") or "")
        sender_id = str(event.get("sender_id") or "")
        if kind != "whoami" and not self.state.is_allowed(chat_id, sender_id):
            log(f"local command {command} rejected for chat_id={chat_id} sender_id={sender_id}")
            return True
        if kind == "whoami":
            if self.state.is_allowed(chat_id, sender_id) or not (
                id_set(self.state.config.get("allowed_chats"))
                or id_set(self.state.config.get("allowed_senders"))
            ):
                await self.reply_text(
                    chat_id,
                    "<b>Your Telegram IDs</b>\n"
                    f"chat_id: <code>{escape_html(chat_id)}</code>\n"
                    f"sender_id: <code>{escape_html(sender_id)}</code>",
                )
            else:
                log(f"whoami rejected for chat_id={chat_id} sender_id={sender_id}")
            return True
        if kind == "help":
            await self.reply_text(chat_id, await self.build_help_text())
        elif kind == "ping":
            await self.reply_text(chat_id, "\U0001f3d3 pong \u2014 connector is alive")
        return True

    async def apply_decision(
        self, chat_id: str, message_id: str, action_id: str, who: str
    ) -> None:
        if not chat_id or not message_id or self.state.bot is None:
            return
        label = DECISION_LABEL.get(action_id, "Received")
        original = self.state.recall(chat_id, message_id)
        suffix = f"{label} by {escape_html(who)}" if who else label
        self.state.note_decision(chat_id, message_id, suffix)
        try:
            if original:
                await self.state.bot.edit_message_text(
                    chat_id=chat_id,
                    message_id=int(message_id),
                    text=truncate(f"{original}\n\n\u2014 {suffix}"),
                    parse_mode=ParseMode.HTML,
                    disable_web_page_preview=True,
                    reply_markup=InlineKeyboardMarkup([]),
                )
            else:
                await self.state.bot.edit_message_reply_markup(
                    chat_id=chat_id,
                    message_id=int(message_id),
                    reply_markup=InlineKeyboardMarkup([]),
                )
        except TelegramError as exc:
            log(f"decision edit skipped: {exc}")

    async def _edit_questionnaire_card(
        self, qs: QuestionnaireState, text: str, markup: InlineKeyboardMarkup
    ) -> None:
        if self.state.bot is None or not qs.chat_id or not qs.message_id:
            return
        try:
            await self.state.bot.edit_message_text(
                chat_id=qs.chat_id,
                message_id=int(qs.message_id),
                text=text,
                parse_mode=ParseMode.HTML,
                disable_web_page_preview=True,
                reply_markup=markup,
            )
        except TelegramError as exc:
            log(f"questionnaire edit skipped: {exc}")

    async def _finish_questionnaire(
        self,
        qs: QuestionnaireState,
        *,
        update_id: Any,
        sender_id: str,
        who: str,
    ) -> dict[str, Any]:
        answers = qs.to_answers()
        summary = render_questionnaire_summary(qs, who)
        self.state.pop_questionnaire(qs.item_id)
        self.state.note_decision(qs.chat_id, qs.message_id, summary)
        await self._edit_questionnaire_card(qs, summary, InlineKeyboardMarkup([]))
        return {
            "event_key": f"tg:{update_id}",
            "kind": "action",
            "chat_id": qs.chat_id,
            "sender_id": sender_id,
            "sender_name": who,
            "action_data": f"ap:{qs.item_id}:answers",
            "answers": answers,
        }

    async def _handle_questionnaire_callback(
        self,
        bot: Bot,
        callback: Any,
        update_id: Any,
        chat_id: str,
        sender_id: str,
        who: str,
        data: str,
    ) -> dict[str, Any] | None:
        if not self.state.is_allowed(chat_id, sender_id):
            await self._answer_callback(bot, callback, "Not authorized")
            return None
        parts = data.split(":")
        if len(parts) < 4:
            await self._answer_callback(bot, callback, "Invalid button")
            return None
        item_id, op = parts[1], parts[2]
        try:
            q_idx = int(parts[3])
            o_idx = int(parts[4]) if len(parts) >= 5 else None
        except ValueError:
            await self._answer_callback(bot, callback, "Invalid button")
            return None

        qs = self.state.get_questionnaire(item_id)
        if qs is None or qs.chat_id != chat_id:
            await self._answer_callback(bot, callback, "Questionnaire expired")
            return None
        if q_idx < 0 or q_idx >= len(qs.questions):
            await self._answer_callback(bot, callback, "Invalid question")
            return None

        q = qs.questions[q_idx]
        options: list[str] = q["options"]

        if op == "t":
            if o_idx is None or o_idx < 0 or o_idx >= len(options):
                await self._answer_callback(bot, callback, "Invalid option")
                return None
            label = options[o_idx]
            current = list(qs.selections.get(q_idx, []))
            if label in current:
                current.remove(label)
            else:
                current.append(label)
            qs.selections[q_idx] = current
            qs.awaiting_custom = None
            card_text, card_markup = render_questionnaire_card(qs)
            await self._edit_questionnaire_card(qs, card_text, card_markup)
            await self._answer_callback(bot, callback, "Updated")
            return None

        if op == "s":
            if o_idx is None or o_idx < 0 or o_idx >= len(options):
                await self._answer_callback(bot, callback, "Invalid option")
                return None
            qs.selections[q_idx] = [options[o_idx]]
            qs.awaiting_custom = None
            if q_idx + 1 >= len(qs.questions):
                await self._answer_callback(bot, callback, "Submitted")
                return await self._finish_questionnaire(
                    qs, update_id=update_id, sender_id=sender_id, who=who
                )
            qs.current = q_idx + 1
            card_text, card_markup = render_questionnaire_card(qs)
            await self._edit_questionnaire_card(qs, card_text, card_markup)
            await self._answer_callback(bot, callback, "Next question")
            return None

        if op == "c":
            qs.current = q_idx
            qs.awaiting_custom = q_idx
            card_text, card_markup = render_questionnaire_card(qs)
            await self._edit_questionnaire_card(qs, card_text, card_markup)
            await self._answer_callback(bot, callback, "Reply with your answer")
            return None

        if op == "b":
            qs.current = max(0, q_idx - 1)
            qs.awaiting_custom = None
            card_text, card_markup = render_questionnaire_card(qs)
            await self._edit_questionnaire_card(qs, card_text, card_markup)
            await self._answer_callback(bot, callback, "Previous question")
            return None

        if op == "n":
            if not qs.selections.get(q_idx):
                await self._answer_callback(bot, callback, "Select at least one option")
                return None
            qs.awaiting_custom = None
            if q_idx + 1 >= len(qs.questions):
                await self._answer_callback(bot, callback, "Submitted")
                return await self._finish_questionnaire(
                    qs, update_id=update_id, sender_id=sender_id, who=who
                )
            qs.current = q_idx + 1
            card_text, card_markup = render_questionnaire_card(qs)
            await self._edit_questionnaire_card(qs, card_text, card_markup)
            await self._answer_callback(bot, callback, "Next question")
            return None

        await self._answer_callback(bot, callback, "Unknown action")
        return None

    async def _answer_callback(self, bot: Bot, callback: Any, text: str) -> None:
        try:
            await bot.answer_callback_query(
                callback_query_id=getattr(callback, "id", ""),
                text=text,
                read_timeout=10,
            )
        except TelegramError as exc:
            log(f"answerCallbackQuery failed: {exc}")

    async def poll_events(self, cursor: str, wait_secs: int, limit: int) -> dict[str, Any]:
        bot = self.require_bot()
        offset: int | None = None
        if cursor:
            try:
                offset = int(cursor)
            except ValueError:
                offset = None
        if offset is None:
            offset = self.state.offset

        poll_timeout = max(0, min(wait_secs, 25))
        capped_limit = max(1, min(limit, 100))
        try:
            updates = await bot.get_updates(
                offset=offset,
                limit=capped_limit,
                timeout=poll_timeout,
                allowed_updates=["message", "edited_message", "callback_query"],
                read_timeout=poll_timeout + 5,
                connect_timeout=10,
            )
        except TelegramError as exc:
            self.state.last_error = str(exc)
            self.state.last_poll_at = time.time()
            raise

        events: list[dict[str, Any]] = []
        next_offset = offset
        for update in updates or []:
            update_id = getattr(update, "update_id", None)
            if isinstance(update_id, int):
                next_offset = (
                    update_id + 1 if next_offset is None else max(next_offset, update_id + 1)
                )

            message = getattr(update, "message", None) or getattr(update, "edited_message", None)
            if message is not None:
                chat = getattr(message, "chat", None)
                user = getattr(message, "from_user", None)
                text = getattr(message, "text", None) or getattr(message, "caption", None) or ""
                chat_id = str(getattr(chat, "id", "") or "")
                event: dict[str, Any] = {
                    "event_key": f"tg:{update_id}",
                    "kind": "message",
                    "chat_id": chat_id,
                    "sender_id": str(getattr(user, "id", "") or ""),
                    "sender_name": sender_name(user),
                    "text": text,
                }
                reply_to = getattr(message, "reply_to_message", None)
                reply_id = getattr(reply_to, "message_id", None) if reply_to is not None else None
                if reply_id is not None:
                    meta = self.state.recall_meta(chat_id, str(reply_id))
                    if meta:
                        item_id = str(meta.get("item_id") or "").strip()
                        qs = self.state.get_questionnaire(item_id) if item_id else None
                        if (
                            qs is not None
                            and qs.chat_id == chat_id
                            and text.strip()
                            and self.state.is_allowed(chat_id, event["sender_id"])
                        ):
                            target_idx = (
                                qs.awaiting_custom
                                if qs.awaiting_custom is not None
                                else qs.current
                            )
                            qs.selections[target_idx] = [text.strip()]
                            qs.awaiting_custom = None
                            if target_idx + 1 < len(qs.questions):
                                qs.current = target_idx + 1
                                card_text, card_markup = render_questionnaire_card(qs)
                                await self._edit_questionnaire_card(
                                    qs, card_text, card_markup
                                )
                            else:
                                events.append(
                                    await self._finish_questionnaire(
                                        qs,
                                        update_id=update_id,
                                        sender_id=event["sender_id"],
                                        who=event["sender_name"],
                                    )
                                )
                            continue
                        key = meta.get("thread_key") or meta.get("item_id")
                        if key:
                            event["thread_key"] = key
                        if text.strip():
                            event["answer_text"] = text.strip()
                if await self.handle_local_command(event):
                    continue
                if chat_id and text.strip() and self.state.is_allowed(chat_id, event["sender_id"]):
                    ctx = self.extension_context()
                    decl = self.extensions.match_declarative_command(text)
                    if decl is not None:
                        cmd_spec, cmd_args = decl
                        decl_kind, decl_out = self.extensions.apply_declarative_command(
                            cmd_spec, cmd_args, event
                        )
                        if decl_kind == "reply":
                            await self._deliver_message(
                                {
                                    "event": "reply",
                                    "chat_id": chat_id,
                                    "text": decl_out,
                                    "markdown": True,
                                }
                            )
                            continue
                        event = decl_out

                    hook_kind, hook_out = await self.extensions.run_inbound_hooks(ctx, event)
                    if hook_kind == "drop":
                        continue
                    if hook_kind == "reply":
                        await self._deliver_message(
                            {
                                "event": "reply",
                                "chat_id": chat_id,
                                "title": hook_out.get("title", ""),
                                "text": hook_out["text"],
                                "markdown": hook_out.get("markdown", True),
                            }
                        )
                        continue
                    event = hook_out
                    self.start_typing(chat_id)
                events.append(event)

            callback = getattr(update, "callback_query", None)
            if callback is not None:
                cb_msg = getattr(callback, "message", None)
                cb_chat = getattr(cb_msg, "chat", None) if cb_msg is not None else None
                cb_user = getattr(callback, "from_user", None)
                data = str(getattr(callback, "data", "") or "")
                chat_id = str(getattr(cb_chat, "id", "") or "")
                message_id = str(getattr(cb_msg, "message_id", "") or "")
                sender_id = str(getattr(cb_user, "id", "") or "")
                who = sender_name(cb_user)
                if data.startswith("q:"):
                    submitted = await self._handle_questionnaire_callback(
                        bot, callback, update_id, chat_id, sender_id, who, data
                    )
                    if submitted is not None:
                        events.append(submitted)
                    continue
                events.append(
                    {
                        "event_key": f"tg:{update_id}",
                        "kind": "action",
                        "chat_id": chat_id,
                        "sender_id": sender_id,
                        "sender_name": who,
                        "action_data": data,
                    }
                )
                action_id = data.rsplit(":", 1)[-1] if ":" in data else data
                toast = DECISION_LABEL.get(action_id, "Received")
                await self._answer_callback(bot, callback, toast)
                await self.apply_decision(chat_id, message_id, action_id, who)

        for event in events:
            log(
                f"inbound {event['kind']} chat_id={event.get('chat_id', '')} sender_id={event.get('sender_id', '')}"
            )

        self.state.offset = next_offset
        self.state.last_poll_at = time.time()
        self.state.last_error = None
        self.state.received_count += len(events)
        return {
            "next_cursor": str(next_offset) if next_offset is not None else cursor,
            "events": events,
        }


def _authorized(request: web.Request, expected_auth: str) -> bool:
    if not expected_auth:
        return True
    header = request.headers.get("Authorization", "").strip()
    expected = f"Bearer {expected_auth}"
    return hmac.compare_digest(header, expected)


SERVICE_KEY: web.AppKey[ConnectorService] = web.AppKey("service", ConnectorService)
STATE_KEY: web.AppKey[ConnectorState] = web.AppKey("state", ConnectorState)
STARTUP_TASKS_KEY: web.AppKey[list[asyncio.Task[Any]]] = web.AppKey("startup_tasks", list)


def create_app(
    *,
    config: dict[str, Any] | None = None,
    token: str | None = None,
    token_source: str | None = None,
    expected_auth: str | None = None,
    bot: Bot | None = None,
    run_startup_tasks: bool = True,
    typing_refresh_secs: float = TYPING_REFRESH_SECS,
    typing_max_secs: float = TYPING_MAX_SECS,
    base_dir: Path | str | None = None,
) -> web.Application:
    cfg = config if config is not None else load_config()
    resolved_token, resolved_source = (
        (token, token_source) if token is not None else resolve_token(cfg)
    )
    auth = (
        expected_auth
        if expected_auth is not None
        else os.environ.get("MEERAI_CONNECTOR_TOKEN", "").strip()
    )

    owns_bot = False
    active_bot = bot
    if active_bot is None and resolved_token:
        api_base = os.environ.get("TELEGRAM_API_BASE", "").strip().rstrip("/")
        request_cfg = HTTPXRequest(connect_timeout=10.0, read_timeout=35.0)
        kwargs: dict[str, Any] = {"token": resolved_token, "request": request_cfg}
        if api_base:
            kwargs["base_url"] = f"{api_base}/bot"
        active_bot = Bot(**kwargs)
        owns_bot = True

    ext_base = Path(base_dir) if base_dir is not None else Path(__file__).resolve().parent
    extensions = ExtensionManager(ext_base, log)
    state = ConnectorState(
        config=cfg,
        token=resolved_token,
        token_source=resolved_source,
        expected_auth=auth,
        bot=active_bot,
        owns_bot=owns_bot,
        extensions=extensions,
    )
    service = ConnectorService(
        state,
        extensions=extensions,
        typing_refresh_secs=typing_refresh_secs,
        typing_max_secs=typing_max_secs,
    )

    @web.middleware
    async def auth_middleware(request: web.Request, handler: Any) -> web.StreamResponse:
        if request.path != "/health" and not _authorized(request, state.expected_auth):
            return web.json_response({"ok": False, "error": "unauthorized"}, status=401)
        return await handler(request)

    async def handle_health(_request: web.Request) -> web.Response:
        ready = state.bot is not None
        detail = "ready" if ready else "TELEGRAM_BOT_TOKEN is not set"
        return web.json_response(
            {"ok": True, "protocol": "hub_v1", "ready": ready, "detail": detail}
        )

    async def handle_ui(_request: web.Request) -> web.Response:
        return web.json_response(state.ui_payload())

    async def handle_events(request: web.Request) -> web.Response:
        cursor = request.query.get("cursor", "")
        try:
            wait_secs = int(request.query.get("wait_secs", "0"))
        except ValueError:
            wait_secs = 0
        try:
            limit = int(request.query.get("limit", "50"))
        except ValueError:
            limit = 50
        try:
            result = await service.poll_events(cursor, wait_secs, limit)
            return web.json_response(result)
        except (TelegramError, RuntimeError) as exc:
            return web.json_response({"ok": False, "error": str(exc)}, status=502)

    async def handle_messages(request: web.Request) -> web.Response:
        try:
            payload = await request.json()
        except Exception:  # noqa: BLE001
            payload = {}
        if not isinstance(payload, dict):
            payload = {}
        try:
            result = await service.send_message(payload)
            return web.json_response(result)
        except (TelegramError, RuntimeError) as exc:
            state.last_error = str(exc)
            return web.json_response({"ok": False, "error": str(exc)}, status=502)

    async def handle_resolved(request: web.Request) -> web.Response:
        try:
            payload = await request.json()
        except Exception:  # noqa: BLE001
            payload = {}
        if not isinstance(payload, dict):
            payload = {}
        return web.json_response(await service.resolve_message(payload))

    async def handle_actions(request: web.Request) -> web.Response:
        try:
            payload = await request.json()
        except Exception:  # noqa: BLE001
            payload = {}
        if not isinstance(payload, dict):
            payload = {}
        return web.json_response(await service.run_action(payload))

    async def on_startup(app: web.Application) -> None:
        if state.bot is not None and state.owns_bot:
            await state.bot.initialize()
        if run_startup_tasks and state.bot is not None:
            app[STARTUP_TASKS_KEY] = [
                asyncio.create_task(service.probe_bot()),
                asyncio.create_task(service.register_commands()),
            ]

    async def on_cleanup(app: web.Application) -> None:
        service.stop_all_typing()
        for task in app.get(STARTUP_TASKS_KEY, []):
            task.cancel()
        if state.bot is not None and state.owns_bot:
            await state.bot.shutdown()

    app = web.Application(middlewares=[auth_middleware])
    app[SERVICE_KEY] = service
    app[STATE_KEY] = state
    app.router.add_get("/health", handle_health)
    app.router.add_get("/ui", handle_ui)
    app.router.add_get("/events", handle_events)
    app.router.add_post("/messages", handle_messages)
    app.router.add_post("/resolved", handle_resolved)
    app.router.add_post("/actions", handle_actions)
    app.on_startup.append(on_startup)
    app.on_cleanup.append(on_cleanup)
    return app


async def _serve(host: str, port: int) -> None:
    app = create_app()
    state: ConnectorState = app[STATE_KEY]
    if not state.token:
        log("TELEGRAM_BOT_TOKEN is not set; /health will report ready=false")
    else:
        log(f"bot token loaded from {state.token_source}")

    runner = web.AppRunner(app, access_log=None)
    await runner.setup()
    site = web.TCPSite(runner, host, port)
    await site.start()
    bound_port = site._server.sockets[0].getsockname()[1]  # noqa: SLF001
    log(f"listening on http://{host}:{bound_port}")

    stop_event = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig_name in ("SIGINT", "SIGTERM"):
        sig = getattr(signal, sig_name, None)
        if sig is not None:
            try:
                loop.add_signal_handler(sig, stop_event.set)
            except NotImplementedError:
                pass
    try:
        await stop_event.wait()
    finally:
        await runner.cleanup()


def main() -> int:
    host = os.environ.get("MEERAI_CONNECTOR_HOST", "127.0.0.1")
    try:
        port = int(os.environ.get("MEERAI_CONNECTOR_PORT", "0"))
    except ValueError:
        port = 0
    try:
        asyncio.run(_serve(host, port))
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
