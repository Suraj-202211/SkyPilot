import "./styles/theme.css";
import {
  cancelTask,
  getState,
  onCoreEvent,
  respondConsent,
  saveSettings,
  startBrain,
  stopBrain,
  submitTask,
  type AppSnapshot,
  type WireCoreEvent,
} from "./services/ipc";

let snapshot: AppSnapshot = {
  brain_status: "Stopped",
  brain_note: null,
  active_mode: "background",
  private_mode: true,
  brain_addr: "ws://127.0.0.1:8765",
};

let promptDraft = "";
let activePrompt: string | null = null;
let pendingConsent: { id: string; title: string; details: string } | null = null;

// Onboarding state (mirrors FreeFall OnboardingView.swift 720x700 flow)
const ONBOARD_KEY = "skypilot_onboarded_v1";
const PROVIDERS = ["OpenAI", "Anthropic", "Gemini", "OpenRouter", "DeepSeek", "Ollama", "Demo"] as const;
let showOnboarding = localStorage.getItem(ONBOARD_KEY) !== "1";
let onboardStep: 1 | 2 | 3 | 4 = 1; // 1=Agent, 2=Share/Disclosure, 3=Permissions, 4=Practice
let selectedProvider: string = "Demo";
let disclosureAccepted = false;

function dataRoutingLine(addr: string, provider: string): string {
  if (provider === "Demo") {
    return "Demo runs locally and never acts. Pick a real model to get work done.";
  }
  if (provider === "Ollama" || addr.includes("127.0.0.1") || addr.includes("localhost")) {
    return "Data stays on this PC.";
  }
  return `Data goes to ${provider} via ${addr}.`;
}

function orbState(): { src: string; cls: string } {
  const s = snapshot.brain_status;
  if (s === "RunningTask" || s === "Starting" || s === "Connecting" || s === "Authenticating") {
    return { src: "/orbs/working.jpg", cls: "working" };
  }
  if (s === "Cancelling" || s === "Stopping" || pendingConsent) {
    return { src: "/orbs/warning.jpg", cls: "warning" };
  }
  if (s === "Failed") {
    return { src: "/orbs/error.jpg", cls: "error" };
  }
  if (s === "Ready") {
    return { src: "/skypilot-logo.jpg", cls: "ready" };
  }
  return { src: "/skypilot-logo.jpg", cls: "idle" };
}

function renderOnboarding(app: HTMLDivElement) {
  const tabIndex = onboardStep <= 2 ? 1 : onboardStep === 3 ? 2 : 3;
  const tabs = [
    { n: 1, label: "Agent" },
    { n: 2, label: "Permissions" },
    { n: 3, label: "Practice" },
  ]
    .map((t) => {
      const cls = t.n === tabIndex ? "ob-tab active" : t.n < tabIndex ? "ob-tab done" : "ob-tab";
      const icon = t.n < tabIndex ? "&#10003;" : String(t.n);
      return `<span class="${cls}"><span>${icon}</span><span>${t.label}</span></span>`;
    })
    .join("");

  const topbar = `
    <div class="ob-topbar" data-tauri-drag-region>
      <div class="ob-brand">
        <img src="/skypilot-logo.jpg" alt="SkyPilot" />
        <span>SkyPilot</span>
      </div>
      <div class="ob-tabs">${tabs}</div>
    </div>
  `;

  if (onboardStep === 1) {
    app.innerHTML = `
      <div class="onboard">
        ${topbar}
        <div class="ob-scroll">
          <div>
            <div class="ob-title">Choose your agent</div>
            <div class="ob-subtitle">Pick a model provider or try Demo with no API key.</div>
          </div>
          <div>
            <div class="ob-section-title">Model provider</div>
            <div class="ob-providers">
              ${PROVIDERS.map(
                (p) =>
                  `<button class="ob-provider ${selectedProvider === p ? "selected" : ""}" data-provider="${p}">${p}</button>`
              ).join("")}
            </div>
          </div>
          <div class="ob-card">
            <div class="ob-field">
              <label>Brain WebSocket endpoint</label>
              <input id="ob-addr" type="text" value="${snapshot.brain_addr}" />
            </div>
            <div class="ob-field">
              <label>Default mode</label>
              <select id="ob-mode">
                ${["background", "guide", "dry-run", "drive"]
                  .map((m) => `<option value="${m}" ${snapshot.active_mode === m ? "selected" : ""}>${m}</option>`)
                  .join("")}
              </select>
            </div>
          </div>
          <div class="ob-note" id="ob-route">${dataRoutingLine(snapshot.brain_addr, selectedProvider)}</div>
        </div>
        <div class="ob-footer">
          <span></span>
          <button class="ob-btn primary" id="ob-next">Continue</button>
        </div>
      </div>
    `;
    app.querySelectorAll<HTMLButtonElement>("[data-provider]").forEach((btn) => {
      btn.onclick = () => {
        selectedProvider = btn.dataset.provider!;
        render();
      };
    });
    const addrInput = app.querySelector<HTMLInputElement>("#ob-addr")!;
    const routeEl = app.querySelector<HTMLDivElement>("#ob-route")!;
    addrInput.oninput = () => {
      snapshot.brain_addr = addrInput.value.trim();
      routeEl.textContent = dataRoutingLine(snapshot.brain_addr, selectedProvider);
    };
    app.querySelector<HTMLSelectElement>("#ob-mode")!.onchange = (e) => {
      snapshot.active_mode = (e.target as HTMLSelectElement).value;
    };
    app.querySelector<HTMLButtonElement>("#ob-next")!.onclick = () => {
      onboardStep = 2;
      render();
    };
    return;
  }

  if (onboardStep === 2) {
    app.innerHTML = `
      <div class="onboard">
        ${topbar}
        <div class="ob-scroll">
          <div>
            <div class="ob-title">What gets sent</div>
            <div class="ob-subtitle">Nothing is captured or sent before you accept this disclosure.</div>
          </div>
          <div class="ob-card">
            <div class="ob-section-title">Data routing</div>
            <div class="ob-note">${dataRoutingLine(snapshot.brain_addr, selectedProvider)}</div>
            <div class="ob-subtitle" style="font-size:13px;">
              When you start a task, SkyPilot sends your prompt and only the context required for the selected mode (<strong>${snapshot.active_mode}</strong>) to your configured Brain endpoint.
            </div>
          </div>
          <label class="onboard-check" style="margin-top:4px;">
            <input type="checkbox" id="ob-consent" ${disclosureAccepted ? "checked" : ""} />
            <span>I understand what is sent and to whom, and consent to continue.</span>
          </label>
        </div>
        <div class="ob-footer">
          <button class="ob-btn" id="ob-back">Back</button>
          <button class="ob-btn primary" id="ob-next" ${disclosureAccepted ? "" : "disabled"}>I understand</button>
        </div>
      </div>
    `;
    app.querySelector<HTMLInputElement>("#ob-consent")!.onchange = (e) => {
      disclosureAccepted = (e.target as HTMLInputElement).checked;
      render();
    };
    app.querySelector<HTMLButtonElement>("#ob-back")!.onclick = () => {
      onboardStep = 1;
      render();
    };
    app.querySelector<HTMLButtonElement>("#ob-next")!.onclick = () => {
      if (!disclosureAccepted) return;
      onboardStep = 3;
      render();
    };
    return;
  }

  if (onboardStep === 3) {
    app.innerHTML = `
      <div class="onboard">
        ${topbar}
        <div class="ob-scroll">
          <div>
            <div class="ob-title">Windows permissions</div>
            <div class="ob-subtitle">SkyPilot runs locally on your desktop. No macOS prompts are required on Windows.</div>
          </div>
          <div class="ob-card">
            <div class="ob-perm-row">
              <div>
                <div class="ob-perm-name">Desktop input &amp; windows</div>
                <div class="ob-perm-desc">Allows SkyPilot to act on apps when you start a task.</div>
              </div>
              <span class="ob-badge">Ready</span>
            </div>
            <div class="ob-perm-row">
              <div>
                <div class="ob-perm-name">Screen context</div>
                <div class="ob-perm-desc">Used only while a task is actively running.</div>
              </div>
              <span class="ob-badge">Ready</span>
            </div>
            <div class="ob-perm-row">
              <div>
                <div class="ob-perm-name">Emergency stop</div>
                <div class="ob-perm-desc">Press Escape twice at any time to immediately cancel.</div>
              </div>
              <span class="ob-badge">Esc &times;2</span>
            </div>
          </div>
        </div>
        <div class="ob-footer">
          <button class="ob-btn" id="ob-back">Back</button>
          <button class="ob-btn primary" id="ob-next">Continue</button>
        </div>
      </div>
    `;
    app.querySelector<HTMLButtonElement>("#ob-back")!.onclick = () => {
      onboardStep = 2;
      render();
    };
    app.querySelector<HTMLButtonElement>("#ob-next")!.onclick = () => {
      onboardStep = 4;
      render();
    };
    return;
  }

  app.innerHTML = `
    <div class="onboard">
      ${topbar}
      <div class="ob-scroll">
        <div>
          <div class="ob-title">You're ready to fly</div>
          <div class="ob-subtitle">Finish setup to open SkyPilot's compact floating bar.</div>
        </div>
        <div class="ob-card">
          <div class="ob-perm-row">
            <div>
              <div class="ob-perm-name">Agent provider</div>
              <div class="ob-perm-desc">${selectedProvider} (${snapshot.brain_addr})</div>
            </div>
            <span class="ob-badge">${snapshot.active_mode}</span>
          </div>
          <div class="ob-perm-row">
            <div>
              <div class="ob-perm-name">Replay setup anytime</div>
              <div class="ob-perm-desc">Press Ctrl+Shift+O inside SkyPilot to reopen onboarding.</div>
            </div>
            <span class="ob-badge">Ctrl+Shift+O</span>
          </div>
        </div>
      </div>
      <div class="ob-footer">
        <button class="ob-btn" id="ob-back">Back</button>
        <button class="ob-btn primary" id="ob-finish">Done</button>
      </div>
    </div>
  `;
  app.querySelector<HTMLButtonElement>("#ob-back")!.onclick = () => {
    onboardStep = 3;
    render();
  };
  app.querySelector<HTMLButtonElement>("#ob-finish")!.onclick = async () => {
    localStorage.setItem(ONBOARD_KEY, "1");
    showOnboarding = false;
    await saveSettings(snapshot.brain_addr, snapshot.active_mode, snapshot.private_mode).catch(() => {});
    render();
  };
}

function render() {
  const app = document.querySelector<HTMLDivElement>("#app");
  if (!app) return;

  if (showOnboarding) {
    renderOnboarding(app);
    return;
  }

  const orb = orbState();
  const isRunning =
    snapshot.brain_status === "RunningTask" ||
    snapshot.brain_status === "Cancelling" ||
    snapshot.brain_status === "Stopping";
  const canStart = snapshot.brain_status === "Stopped" || snapshot.brain_status === "Failed";

  if (pendingConsent) {
    const id = pendingConsent.id;
    app.innerHTML = `
      <div class="pill warning" data-tauri-drag-region>
        <div class="orb-wrap"><img src="${orb.src}" class="orb-img ${orb.cls}" alt="SkyPilot" /></div>
        <span class="pill-status" title="${pendingConsent.details}">${pendingConsent.title}</span>
        <button class="pill-btn danger" id="deny-btn">Deny</button>
        <button class="pill-btn primary" id="approve-btn">Allow</button>
      </div>
    `;
    app.querySelector<HTMLButtonElement>("#deny-btn")!.onclick = () => {
      pendingConsent = null;
      respondConsent(id, false);
      render();
    };
    app.querySelector<HTMLButtonElement>("#approve-btn")!.onclick = () => {
      pendingConsent = null;
      respondConsent(id, true);
      render();
    };
    return;
  }

  if (isRunning) {
    app.innerHTML = `
      <div class="pill working" data-tauri-drag-region>
        <div class="orb-wrap"><img src="${orb.src}" class="orb-img ${orb.cls}" alt="SkyPilot" /></div>
        <span class="pill-status">${activePrompt ?? snapshot.brain_status}</span>
        <button class="pill-btn danger" id="stop-task" ${snapshot.brain_status !== "RunningTask" ? "disabled" : ""}>Stop</button>
      </div>
    `;
    app.querySelector<HTMLButtonElement>("#stop-task")!.onclick = () => cancelTask();
    return;
  }

  app.innerHTML = `
    <div class="pill ${orb.cls}" data-tauri-drag-region>
      <div class="orb-wrap"><img src="${orb.src}" class="orb-img ${orb.cls}" alt="SkyPilot" /></div>
      <input
        id="prompt-input"
        class="pill-input"
        type="text"
        value="${promptDraft.replace(/"/g, "&quot;")}"
        placeholder="${canStart ? "Control computer..." : "Ask SkyPilot..."}"
      />
      ${
        canStart
          ? `<button class="pill-btn primary" id="brain-btn">Start</button>`
          : `<button class="pill-btn primary" id="run-btn" ${snapshot.brain_status !== "Ready" ? "disabled" : ""}>Run</button>
             <button class="pill-btn" id="brain-btn" title="Stop Brain">Off</button>`
      }
    </div>
  `;

  const input = app.querySelector<HTMLInputElement>("#prompt-input")!;
  input.focus();
  input.oninput = () => {
    promptDraft = input.value;
  };
  input.onkeydown = async (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      if (canStart) {
        await startBrain(snapshot.brain_addr).catch(() => {});
      } else if (snapshot.brain_status === "Ready" && promptDraft.trim()) {
        activePrompt = promptDraft.trim();
        promptDraft = "";
        await submitTask(activePrompt, snapshot.active_mode, snapshot.private_mode).catch(() => {});
      }
      render();
    }
  };

  app.querySelector<HTMLButtonElement>("#brain-btn")!.onclick = async () => {
    if (canStart) await startBrain(snapshot.brain_addr).catch(() => {});
    else await stopBrain().catch(() => {});
    render();
  };

  const runBtn = app.querySelector<HTMLButtonElement>("#run-btn");
  if (runBtn) {
    runBtn.onclick = async () => {
      const text = promptDraft.trim();
      if (!text) return;
      activePrompt = text;
      promptDraft = "";
      await submitTask(text, snapshot.active_mode, snapshot.private_mode).catch(() => {});
      render();
    };
  }
}

async function boot() {
  try {
    snapshot = await getState();
  } catch {}
  await onCoreEvent((evt: WireCoreEvent) => {
    if (evt.kind === "brain_status_changed") {
      snapshot.brain_status = evt.status;
      snapshot.brain_note = evt.note;
    } else if (evt.kind === "consent_requested") {
      pendingConsent = { id: evt.id, title: evt.title, details: evt.details };
    } else if (evt.kind === "consent_resolved") {
      pendingConsent = null;
    }
    render();
  }).catch(() => {});

  // Skydive-style safety abort: double-tap Escape within 600ms
  // Replay onboarding anytime with Ctrl+Shift+O
  let lastEscMs = 0;
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "o") {
      e.preventDefault();
      showOnboarding = true;
      onboardStep = 1;
      disclosureAccepted = false;
      render();
      return;
    }
    if (e.key === "Escape" && snapshot.brain_status === "RunningTask") {
      const now = Date.now();
      if (now - lastEscMs <= 600) {
        lastEscMs = 0;
        cancelTask();
      } else {
        lastEscMs = now;
      }
    }
  });

  render();
}

boot();
