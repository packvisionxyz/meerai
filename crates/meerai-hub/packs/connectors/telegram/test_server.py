#!/usr/bin/env python3
"""Tests for the official Meerai Hub Telegram connector server."""

from __future__ import annotations

import asyncio
import json
from types import SimpleNamespace
from unittest.mock import AsyncMock

import pytest
from aiohttp.test_utils import TestClient, TestServer
from telegram.constants import ChatAction

import server


class FakeBot:
    def __init__(self) -> None:
        self.sent_messages: list[dict] = []
        self.chat_actions: list[dict] = []
        self.edited_texts: list[dict] = []
        self.edited_markups: list[dict] = []
        self.answered_callbacks: list[dict] = []
        self.updates: list = []
        self.next_message_id = 100
        self.get_me = AsyncMock(return_value=SimpleNamespace(username="test_hub_bot"))
        self.set_my_commands = AsyncMock(return_value=True)
        self.initialize = AsyncMock()
        self.shutdown = AsyncMock()

    async def send_message(self, **kwargs):
        self.next_message_id += 1
        record = dict(kwargs)
        record["message_id"] = self.next_message_id
        self.sent_messages.append(record)
        return SimpleNamespace(message_id=self.next_message_id)

    async def send_chat_action(self, **kwargs):
        self.chat_actions.append(dict(kwargs))
        return True

    async def edit_message_text(self, **kwargs):
        self.edited_texts.append(dict(kwargs))
        return SimpleNamespace(message_id=kwargs.get("message_id"))

    async def edit_message_reply_markup(self, **kwargs):
        self.edited_markups.append(dict(kwargs))
        return SimpleNamespace(message_id=kwargs.get("message_id"))

    async def answer_callback_query(self, **kwargs):
        self.answered_callbacks.append(dict(kwargs))
        return True

    async def get_updates(self, **kwargs):
        items = list(self.updates)
        self.updates.clear()
        return items


def make_client(
    bot: FakeBot | None,
    *,
    config: dict | None = None,
    token: str | None = "123:ABC",
    auth: str = "secret-token",
    typing_refresh_secs: float = 4.0,
    typing_max_secs: float = 300.0,
    base_dir=None,
) -> TestClient:
    app = server.create_app(
        config=config or {"chat_id": "555", "allowed_chats": "555"},
        token=token,
        token_source="TELEGRAM_BOT_TOKEN" if token else None,
        expected_auth=auth,
        bot=bot,
        run_startup_tasks=False,
        typing_refresh_secs=typing_refresh_secs,
        typing_max_secs=typing_max_secs,
        base_dir=base_dir,
    )
    return TestClient(TestServer(app))


@pytest.mark.asyncio
async def test_health_and_bearer_auth() -> None:
    bot = FakeBot()
    async with make_client(bot) as client:
        resp = await client.get("/health")
        assert resp.status == 200
        data = await resp.json()
        assert data == {"ok": True, "protocol": "hub_v1", "ready": True, "detail": "ready"}

        unauth = await client.get("/ui")
        assert unauth.status == 401

        authed = await client.get("/ui", headers={"Authorization": "Bearer secret-token"})
        assert authed.status == 200
        ui = await authed.json()
        assert ui["fields"]["pack_version"] == f"v{server.PACK_VERSION}"


@pytest.mark.asyncio
async def test_health_not_ready_without_token() -> None:
    app = server.create_app(
        config={},
        token="",
        token_source=None,
        expected_auth="secret-token",
        bot=None,
        run_startup_tasks=False,
    )
    async with TestClient(TestServer(app)) as client:
        resp = await client.get("/health")
        assert resp.status == 200
        data = await resp.json()
        assert data["ready"] is False


@pytest.mark.asyncio
async def test_send_message_suppresses_completion_and_builds_keyboard() -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot) as client:
        suppressed = await client.post(
            "/messages",
            headers=headers,
            json={"event": "completion", "title": "Done", "text": "Finished"},
        )
        assert suppressed.status == 200
        assert (await suppressed.json())["suppressed"] is True
        assert bot.sent_messages == []

        sent = await client.post(
            "/messages",
            headers=headers,
            json={
                "event": "approval",
                "item_id": "abc123",
                "title": "Approve tool",
                "text": "Run code-shell?",
                "actions": [
                    {"id": "accept", "label": "Approve", "decision": "accept", "callback": "ap:abc123:accept"},
                    {"id": "decline", "label": "Decline", "decision": "decline", "callback": "ap:abc123:decline"},
                ],
            },
        )
        assert sent.status == 200
        body = await sent.json()
        assert body["ok"] is True
        assert body["chat_id"] == "555"
        assert len(bot.sent_messages) == 1
        markup = bot.sent_messages[0]["reply_markup"]
        assert markup.inline_keyboard[0][0].callback_data == "ap:abc123:accept"

        resolved = await client.post(
            "/resolved",
            headers=headers,
            json={
                "item_id": "abc123",
                "external_message_id": body["message_id"],
                "chat_id": "555",
                "status": "resolved",
            },
        )
        assert resolved.status == 200
        assert len(bot.edited_texts) == 1
        assert "resolved" in bot.edited_texts[0]["text"]


@pytest.mark.asyncio
async def test_events_local_commands_reply_correlation_and_callbacks() -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot) as client:
        sent = await client.post(
            "/messages",
            headers=headers,
            json={
                "event": "question",
                "item_id": "q-short",
                "title": "Question",
                "text": "Which target?",
            },
        )
        sent_msg_id = int((await sent.json())["message_id"])

        bot.updates = [
            SimpleNamespace(
                update_id=10,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/ping",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=11,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="staging",
                    caption=None,
                    reply_to_message=SimpleNamespace(message_id=sent_msg_id),
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=12,
                message=None,
                edited_message=None,
                callback_query=SimpleNamespace(
                    id="cb-1",
                    data="ap:q-short:accept",
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    message=SimpleNamespace(chat=SimpleNamespace(id=555), message_id=sent_msg_id),
                ),
            ),
        ]

        polled = await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)
        assert polled.status == 200
        payload = await polled.json()
        assert payload["next_cursor"] == "13"
        assert len(payload["events"]) == 2
        assert payload["events"][0]["kind"] == "message"
        assert payload["events"][0]["thread_key"] == "q-short"
        assert payload["events"][0]["answer_text"] == "staging"
        assert payload["events"][1]["kind"] == "action"
        assert payload["events"][1]["action_data"] == "ap:q-short:accept"
        assert any("pong" in m["text"] for m in bot.sent_messages)
        assert len(bot.answered_callbacks) == 1


@pytest.mark.asyncio
async def test_custom_actions_send_test_and_approval() -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot) as client:
        res1 = await client.post("/actions", headers=headers, json={"action_id": "send_test"})
        assert res1.status == 200
        assert (await res1.json())["ok"] is True

        res2 = await client.post(
            "/actions", headers=headers, json={"action_id": "send_test_approval"}
        )
        assert res2.status == 200
        assert (await res2.json())["ok"] is True
        assert len(bot.sent_messages) == 2
        assert bot.sent_messages[1]["reply_markup"] is not None


@pytest.mark.asyncio
async def test_typing_indicator_lifecycle() -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot, typing_refresh_secs=0.05, typing_max_secs=5.0) as client:
        bot.updates = [
            SimpleNamespace(
                update_id=1,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/ping",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=2,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=999),
                    from_user=SimpleNamespace(id=99, first_name="Other", last_name="", username="other"),
                    text="unauthorized",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
        ]
        await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)
        await asyncio.sleep(0.08)
        assert bot.chat_actions == []

        bot.updates = [
            SimpleNamespace(
                update_id=3,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/status",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            )
        ]
        await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)
        await asyncio.sleep(0.14)
        assert len(bot.chat_actions) >= 2
        assert all(a["action"] == ChatAction.TYPING and a["chat_id"] == "555" for a in bot.chat_actions)

        await client.post(
            "/messages",
            headers=headers,
            json={"event": "completion", "chat_id": "555", "title": "Done", "text": "Ignored"},
        )
        count_before = len(bot.chat_actions)
        await asyncio.sleep(0.12)
        assert len(bot.chat_actions) > count_before

        await client.post(
            "/messages",
            headers=headers,
            json={"event": "reply", "chat_id": "555", "title": "Reply", "text": "All clear"},
        )
        stopped_count = len(bot.chat_actions)
        await asyncio.sleep(0.12)
        assert len(bot.chat_actions) == stopped_count

        bot.updates = [
            SimpleNamespace(
                update_id=4,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/tasks",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            )
        ]
        await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)
        await asyncio.sleep(0.08)
        res = await client.post(
            "/resolved",
            headers=headers,
            json={"item_id": "run-item-1", "chat_id": "555", "status": "expired"},
        )
        assert res.status == 200
        resolved_count = len(bot.chat_actions)
        await asyncio.sleep(0.12)
        assert len(bot.chat_actions) == resolved_count


@pytest.mark.asyncio
async def test_markdown_rendered_to_html_and_plain_fallback() -> None:
    md = (
        "# Summary\n\n"
        "**/status — PackVision** · `packvision_hub_bot`\n"
        "- Worker `PackVision-support` parked on *approval*\n"
        "- Keep snake_case_name intact and [docs](https://example.com/a?x=1&y=2)\n\n"
        "| Trigger | Spec | State |\n"
        "|---|---|---|\n"
        "| support triage | `0 * * * *` | **enabled** |\n\n"
        "```python\nif x < 10:\n    print('ok')\n```"
    )
    rendered = server.build_text({"event": "reply", "title": "Reply", "text": md})
    assert not rendered.startswith("<b>Reply</b>")
    assert "<b>Summary</b>" in rendered
    assert "<b>/status — PackVision</b>" in rendered
    assert "<code>packvision_hub_bot</code>" in rendered
    assert "• Worker <code>PackVision-support</code> parked on <i>approval</i>" in rendered
    assert "snake_case_name" in rendered
    assert '<a href="https://example.com/a?x=1&amp;y=2">docs</a>' in rendered
    assert "<pre>Trigger        | Spec      | State" in rendered
    assert "<pre><code>if x &lt; 10:" in rendered

    bot = FakeBot()
    original_send = bot.send_message
    attempts = 0

    async def flaky_send(**kwargs):
        nonlocal attempts
        attempts += 1
        if attempts == 1 and kwargs.get("parse_mode") is not None:
            raise server.TelegramError("Bad Request: can't parse entities: Unclosed start tag")
        return await original_send(**kwargs)

    bot.send_message = flaky_send
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot) as client:
        res = await client.post(
            "/messages",
            headers=headers,
            json={"event": "reply", "title": "Reply", "text": "**Hello** world"},
        )
        assert res.status == 200
        assert (await res.json())["ok"] is True
        assert attempts == 2
        assert bot.sent_messages[-1].get("parse_mode") is None
        assert bot.sent_messages[-1]["text"] == "Hello world"


@pytest.mark.asyncio
async def test_declarative_extensions_yml(tmp_path) -> None:
    (tmp_path / "extensions.yml").write_text(
        """
version: 1
suppress_events:
  - heartbeat
commands:
  - command: kpi
    description: Show quick KPI help
    mode: local
    reply: "**KPI**: `{args}`"
  - command: ads
    description: Route ads audit
    mode: orchestrator
    prompt_template: "Run Meta ads audit for: {args}"
    thread_key: ads-audit
outbound_routes:
  - match:
      event: approval
      text_contains: "[ADS]"
    chat_id: "-100999"
    message_thread_id: 42
    title_prefix: "[Ads Ops] "
  - match:
      event: failed_run
      text_contains: "ignore-me"
    suppress: true
""",
        encoding="utf-8",
    )

    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot, base_dir=tmp_path) as client:
        service = client.app[server.SERVICE_KEY]
        await service.register_commands()
        cmd_names = [c.command for c in bot.set_my_commands.call_args.args[0]]
        assert "kpi" in cmd_names
        assert "ads" in cmd_names

        ui_resp = await client.get("/ui", headers=headers)
        ui_data = await ui_resp.json()
        assert ui_data["fields"]["extensions"] == "extensions.yml"

        bot.updates = [
            SimpleNamespace(
                update_id=20,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/help",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=21,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/kpi ROAS",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=22,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/ads winter",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
        ]
        polled = await (await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)).json()
        assert len(polled["events"]) == 1
        assert polled["events"][0]["text"] == "Run Meta ads audit for: winter"
        assert polled["events"][0]["thread_key"] == "ads-audit"
        assert len(bot.sent_messages) == 2
        assert "Extension commands" in bot.sent_messages[0]["text"]
        assert "/kpi" in bot.sent_messages[0]["text"]
        assert "<b>KPI</b>: <code>ROAS</code>" in bot.sent_messages[1]["text"]

        routed = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "approval", "item_id": "a-1", "title": "Need OK", "text": "[ADS] Launch campaign"},
            )
        ).json()
        assert routed["chat_id"] == "-100999"
        assert bot.sent_messages[-1]["message_thread_id"] == 42
        assert "<b>[Ads Ops] Need OK</b>" in bot.sent_messages[-1]["text"]

        suppressed_hb = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "heartbeat", "title": "Tick", "text": "hb"},
            )
        ).json()
        assert suppressed_hb["suppressed"] is True

        suppressed_route = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "failed_run", "title": "Fail", "text": "ignore-me"},
            )
        ).json()
        assert suppressed_route["suppressed"] is True


@pytest.mark.asyncio
async def test_python_plugin_extensions_and_secret_isolation(tmp_path) -> None:
    ext_dir = tmp_path / "extensions"
    ext_dir.mkdir()
    (ext_dir / "01_hooks.py").write_text(
        """
EXT_API_VERSION = 1

async def register_commands(ctx):
    assert "TELEGRAM_BOT_TOKEN" not in ctx.config
    assert "bot_token" not in ctx.config
    return [{"command": "localping", "description": "Plugin local ping"}]

def on_inbound(ctx, event):
    txt = event.get("text", "")
    if txt.startswith("/localping"):
        return {"action": "reply", "text": "**Plugin OK**"}
    if txt == "dropme":
        return {"action": "drop"}
    if txt.startswith("rewrite "):
        return {"action": "rewrite", "text": "REWRITTEN:" + txt[8:], "thread_key": "plugin-tk"}
    return None

async def on_outbound(ctx, payload):
    if payload.get("text") == "DROP_OUT":
        return {"action": "drop"}
    updated = dict(payload)
    updated["text"] = f"{payload.get('text', '')} [hooked]"
    return updated

async def on_action(ctx, action_id, payload):
    if action_id == "ping_plugin":
        await ctx.send_message("Action fired")
        return {"ok": True, "detail": "plugin action ok"}
    return None
""",
        encoding="utf-8",
    )

    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    cfg = {
        "chat_id": "555",
        "allowed_chats": "555",
        "bot_token": "should-be-filtered",
        "TELEGRAM_BOT_TOKEN": "123:ABC",
    }
    async with make_client(bot, config=cfg, base_dir=tmp_path) as client:
        service = client.app[server.SERVICE_KEY]
        await service.register_commands()
        cmd_names = [c.command for c in bot.set_my_commands.call_args.args[0]]
        assert "localping" in cmd_names

        ui_data = await (await client.get("/ui", headers=headers)).json()
        assert ui_data["fields"]["extensions"] == "01_hooks.py"

        bot.updates = [
            SimpleNamespace(
                update_id=30,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="/localping",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=31,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="dropme",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=32,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="rewrite hello",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
        ]
        polled = await (await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)).json()
        assert len(polled["events"]) == 1
        assert polled["events"][0]["text"] == "REWRITTEN:hello"
        assert polled["events"][0]["thread_key"] == "plugin-tk"
        assert any("<b>Plugin OK</b>" in m["text"] for m in bot.sent_messages)

        out_drop = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "reply", "text": "DROP_OUT"},
            )
        ).json()
        assert out_drop["suppressed"] is True

        out_mod = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "reply", "text": "Hello"},
            )
        ).json()
        assert out_mod["ok"] is True
        assert "Hello [hooked]" in bot.sent_messages[-1]["text"]

        act = await (
            await client.post(
                "/actions",
                headers=headers,
                json={"action_id": "ping_plugin"},
            )
        ).json()
        assert act["ok"] is True
        assert act["detail"] == "plugin action ok"
        assert "Action fired" in bot.sent_messages[-1]["text"]


@pytest.mark.asyncio
async def test_extension_fault_and_unauthorized_isolation(tmp_path) -> None:
    (tmp_path / "extensions.yml").write_text("version: 99\n", encoding="utf-8")
    ext_dir = tmp_path / "extensions"
    ext_dir.mkdir()
    (ext_dir / "01_bad_ver.py").write_text("EXT_API_VERSION = 99\n", encoding="utf-8")
    (ext_dir / "02_raising.py").write_text(
        """
EXT_API_VERSION = 1

def on_inbound(ctx, event):
    raise RuntimeError("boom inbound")

def on_outbound(ctx, payload):
    raise RuntimeError("boom outbound")
""",
        encoding="utf-8",
    )

    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot, base_dir=tmp_path) as client:
        bot.updates = [
            SimpleNamespace(
                update_id=40,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=999),
                    from_user=SimpleNamespace(id=1, first_name="Stranger", last_name="", username="x"),
                    text="unauthorized",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
            SimpleNamespace(
                update_id=41,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="still works",
                    caption=None,
                    reply_to_message=None,
                ),
                edited_message=None,
                callback_query=None,
            ),
        ]
        polled = await (await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)).json()
        assert len(polled["events"]) == 2
        assert polled["events"][1]["text"] == "still works"

        out_res = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "reply", "text": "Delivered"},
            )
        ).json()
        assert out_res["ok"] is True
        assert "Delivered" in bot.sent_messages[-1]["text"]

        ui_data = await (await client.get("/ui", headers=headers)).json()
        assert "02_raising.py" in ui_data["fields"]["extensions"]
        assert "error" in ui_data["fields"]["extensions"]
        assert "boom inbound" in ui_data["fields"]["extension_errors"]
        assert "boom outbound" in ui_data["fields"]["extension_errors"]


@pytest.mark.asyncio
async def test_message_event_skips_default_title_and_keeps_custom_title(tmp_path) -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot, base_dir=tmp_path) as client:
        plain_res = await (
            await client.post(
                "/messages",
                headers=headers,
                json={"event": "message", "text": "Station 3 went offline"},
            )
        ).json()
        assert plain_res["ok"] is True
        assert bot.sent_messages[-1]["text"] == "Station 3 went offline"

        titled_res = await (
            await client.post(
                "/messages",
                headers=headers,
                json={
                    "event": "message",
                    "title": "Station Alert",
                    "text": "Station 3 went offline",
                },
            )
        ).json()
        assert titled_res["ok"] is True
        assert "<b>Station Alert</b>" in bot.sent_messages[-1]["text"]
        assert "Station 3 went offline" in bot.sent_messages[-1]["text"]


@pytest.mark.asyncio
async def test_questionnaire_single_multi_custom_back_and_auth(tmp_path) -> None:
    bot = FakeBot()
    headers = {"Authorization": "Bearer secret-token"}
    async with make_client(bot, base_dir=tmp_path) as client:
        sent = await (
            await client.post(
                "/messages",
                headers=headers,
                json={
                    "event": "question",
                    "item_id": "q1234",
                    "title": "[Question q1234]",
                    "workspace_name": "PackVision",
                    "actions": [],
                    "questions": [
                        {
                            "header": "Environment",
                            "prompt": "Which environment?",
                            "options": ["staging", "prod"],
                            "multi_select": False,
                        },
                        {
                            "header": "Channels",
                            "prompt": "Notify which channels?",
                            "options": ["Telegram", "Email"],
                            "multi_select": True,
                        },
                        {
                            "header": "Note",
                            "prompt": "Any extra context?",
                            "options": [],
                            "multi_select": False,
                        },
                    ],
                },
            )
        ).json()
        assert sent["ok"] is True
        msg_id = int(sent["message_id"])

        def cb_update(uid: int, data: str, sender: int = 42, chat: int = 555):
            return SimpleNamespace(
                update_id=uid,
                message=None,
                edited_message=None,
                callback_query=SimpleNamespace(
                    id=f"cb-{uid}",
                    data=data,
                    from_user=SimpleNamespace(id=sender, first_name="Nam", last_name="", username="nam"),
                    message=SimpleNamespace(message_id=msg_id, chat=SimpleNamespace(id=chat)),
                ),
            )

        # Unauthorized tap is rejected and does not advance.
        bot.updates = [cb_update(1, "q:q1234:s:0:1", sender=999, chat=999)]
        polled = await (await client.get("/events?cursor=&wait_secs=0&limit=50", headers=headers)).json()
        assert polled["events"] == []

        # Single-choice advances to question 2.
        bot.updates = [cb_update(2, "q:q1234:s:0:1")]
        polled = await (await client.get("/events?cursor=2&wait_secs=0&limit=50", headers=headers)).json()
        assert polled["events"] == []

        # Empty multi-choice Next is rejected.
        bot.updates = [cb_update(3, "q:q1234:n:1")]
        polled = await (await client.get("/events?cursor=3&wait_secs=0&limit=50", headers=headers)).json()
        assert polled["events"] == []

        # Toggle both options, go Back, pick staging instead, advance, submit multi-choice.
        bot.updates = [
            cb_update(4, "q:q1234:t:1:0"),
            cb_update(5, "q:q1234:t:1:1"),
            cb_update(6, "q:q1234:b:1"),
            cb_update(7, "q:q1234:s:0:0"),
            cb_update(8, "q:q1234:n:1"),
        ]
        polled = await (await client.get("/events?cursor=4&wait_secs=0&limit=50", headers=headers)).json()
        assert polled["events"] == []

        # Reply with custom text for question 3 -> emits full structured answers.
        bot.updates = [
            SimpleNamespace(
                update_id=9,
                message=SimpleNamespace(
                    chat=SimpleNamespace(id=555),
                    from_user=SimpleNamespace(id=42, first_name="Nam", last_name="", username="nam"),
                    text="roll out at noon",
                    caption=None,
                    reply_to_message=SimpleNamespace(message_id=msg_id),
                ),
                edited_message=None,
                callback_query=None,
            )
        ]
        polled = await (await client.get("/events?cursor=9&wait_secs=0&limit=50", headers=headers)).json()
        assert len(polled["events"]) == 1
        ev = polled["events"][0]
        assert ev["kind"] == "action"
        assert ev["action_data"] == "ap:q1234:answers"
        assert ev["answers"] == [
            {"header": "Environment", "selected": ["staging"]},
            {"header": "Channels", "selected": ["Telegram", "Email"]},
            {"header": "Note", "selected": ["roll out at noon"]},
        ]

        # /resolved cleans up active questionnaire state cleanly.
        await client.post(
            "/messages",
            headers=headers,
            json={
                "event": "question",
                "item_id": "q9999",
                "actions": [],
                "questions": [
                    {"header": "Pick", "prompt": "One?", "options": ["A", "B"], "multi_select": False}
                ],
            },
        )
        service = client.app[server.SERVICE_KEY]
        assert service.state.get_questionnaire("q9999") is not None
        await client.post(
            "/resolved",
            headers=headers,
            json={"item_id": "q9999", "chat_id": "555", "status": "resolved"},
        )
        assert service.state.get_questionnaire("q9999") is None
