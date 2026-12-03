import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./style.css";

const id = location.pathname.match(/^\/approvals\/(\d+)$/)?.[1];
const token = new URLSearchParams(location.hash.slice(1)).get("token") || "";
const endpoint = "/api/v1/approvals/" + id;
const statusText = {
  pending: "Chờ duyệt",
  approved: "Đã duyệt",
  rejected: "Đã từ chối",
  expired: "Đã hết hạn",
  superseded: "Đã thay bản mới",
};

async function api(path, method = "GET", data, csrf) {
  const headers = {};
  if (data) headers["Content-Type"] = "application/json";
  if (csrf) headers["X-CSRF-Token"] = csrf;
  const res = await fetch(path, {
    method,
    headers,
    body: data && JSON.stringify(data),
    cache: "no-store",
  });
  if (!res.ok) throw Object.assign(new Error(), { status: res.status });
  return res.status === 204 ? null : res.json();
}

function App() {
  const [session, setSession] = useState(null);
  const [draft, setDraft] = useState(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [locked, setLocked] = useState(false);
  const valid = id && /^[a-f\d]{64}$/i.test(token);

  async function load() {
    let current;
    try {
      current = await api("/api/v1/sessions/current");
    } catch (e) {
      if (e.status === 401) {
        setSession(null);
        setDraft(null);
        return;
      }
      throw e;
    }
    setSession(current);
    setDraft(await api(endpoint));
  }
  function report(e) {
    if (e.status === 401) {
      setSession(null);
      setDraft(null);
    }
    setError(
      {
        401: "Vui lòng kiểm tra thông tin đăng nhập hoặc đăng nhập lại.",
        403: "Tài khoản hoặc mã xác nhận chưa hợp lệ.",
        404: "Yêu cầu không còn khả dụng với tài khoản này.",
        409: "Bản duyệt đã thay đổi hoặc hết hạn. Hãy mở liên kết mới nhất.",
      }[e.status] || "Không thể hoàn tất. Vui lòng thử lại.",
    );
    if (e.status === 409) setLocked(true);
  }
  async function perform(work) {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      report(e);
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    if (valid) perform(load);
    else setBusy(false);
  }, []);
  async function login(e) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    await perform(async () => {
      await api("/api/v1/sessions", "POST", {
        email: form.get("email"),
        password: form.get("password"),
      });
      await load();
    });
  }
  async function decide(decision) {
    await perform(async () => {
      await api(
        endpoint + "/decisions",
        "POST",
        { decision, revision: draft.revision, token },
        session.csrf_token,
      );
      setDraft({
        ...draft,
        status: decision === "approve" ? "approved" : "rejected",
      });
    });
  }
  return (
    <>
      <header>
        <strong>AutoMarketing</strong>
        {session && (
          <button
            className="logout"
            disabled={busy}
            onClick={() =>
              perform(async () => {
                await api(
                  "/api/v1/sessions/current",
                  "DELETE",
                  null,
                  session.csrf_token,
                );
                setSession(null);
                setDraft(null);
                setLocked(false);
              })
            }
          >
            Đăng xuất
          </button>
        )}
      </header>
      <main>
        <p className="section">Messenger</p>
        <h1>Duyệt tin nhắn</h1>
        {!valid ? (
          <p role="alert">
            Liên kết không hợp lệ. Hãy mở liên kết đầy đủ trong thông báo Zalo.
          </p>
        ) : !session && !busy ? (
          <form onSubmit={login}>
            <h2>Đăng nhập để xem yêu cầu</h2>
            <label>
              Email
              <input
                name="email"
                type="email"
                autoComplete="username"
                required
              />
            </label>
            <label>
              Mật khẩu
              <input
                name="password"
                type="password"
                autoComplete="current-password"
                required
              />
            </label>
            <button>Đăng nhập</button>
          </form>
        ) : draft ? (
          <article>
            <div className="summary">
              <h2>Yêu cầu #{id}</h2>
              <span className="status" role="status">
                {statusText[draft.status] || draft.status}
              </span>
            </div>
            <dl>
              {[
                ["Page", draft.page],
                ["Hội thoại", draft.conversation_id],
                ["Phiên bản", draft.revision],
                [
                  "Hạn duyệt",
                  new Date(draft.expires_at).toLocaleString("vi-VN"),
                ],
              ].map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
            <h3>Nội dung trả lời</h3>
            <div className="message">{draft.text}</div>
            {draft.status === "pending" && !locked && (
              <footer>
                <button disabled={busy} onClick={() => decide("approve")}>
                  Duyệt tin nhắn
                </button>
                <button
                  className="secondary"
                  disabled={busy}
                  onClick={() => decide("reject")}
                >
                  Từ chối
                </button>
              </footer>
            )}
          </article>
        ) : busy ? (
          <p role="status">Đang tải…</p>
        ) : null}
        {error && (
          <p role="alert">
            {error}{" "}
            {session && !draft && (
              <button className="secondary" onClick={() => perform(load)}>
                Tải lại
              </button>
            )}
          </p>
        )}
      </main>
    </>
  );
}
createRoot(document.getElementById("root")).render(<App />);
