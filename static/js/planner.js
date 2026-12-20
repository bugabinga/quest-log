const completions = (q) => q.weeklyTarget ?? 1;
const root = globalThis.document?.getElementById("weekly-planner");
if (root) mount(root);

export function splitExp(quests, free) {
  const costs = [...new Set(quests.map(completions))];
  const step = Math.min(...costs);
  // Minimum reachable sum for each residue. Adding the smallest cost preserves the residue.
  const minimum = Array(step).fill(Infinity);
  minimum[0] = 0;
  for (let pass = 1; pass < step; pass++) {
    for (let residue = 0; residue < step; residue++) {
      for (const cost of costs) {
        const next = (residue + cost) % step;
        minimum[next] = Math.min(minimum[next], minimum[residue] + cost);
      }
    }
  }
  const reachable = (exp) => exp >= 0 && exp >= minimum[exp % step];
  if (!reachable(free)) return null;

  const weights = quests.reduce((sum, q) => sum + q.weight * completions(q), 0);
  let left = free;
  const shares = quests.map((q) => {
    const cost = completions(q);
    const points = free * q.weight;
    const exp = Math.floor(points / weights);
    left -= exp * cost;
    return { q, cost, exp, remainder: points % weights };
  });
  shares.sort((a, b) => b.remainder - a.remainder); // Stable ties follow plan order.
  // Back off rounded-down shares only if their leftover cannot be spent.
  while (!reachable(left)) {
    for (let i = shares.length - 1; i >= 0 && !reachable(left); i--) {
      const share = shares[i];
      if (share.exp === 0) continue;
      share.exp--;
      left += share.cost;
    }
  }
  while (left > 0) {
    for (const share of shares) {
      if (!reachable(left - share.cost)) continue;
      share.exp++;
      left -= share.cost;
    }
  }
  return shares;
}

function mount(root) {
  const endpoint = "/editor/plan";
  const days = [1, 2, 3, 4, 5, 6, 0].map((id, i) => ({
    id,
    name: [
      "Monday",
      "Tuesday",
      "Wednesday",
      "Thursday",
      "Friday",
      "Saturday",
      "Sunday",
    ][i],
  }));
  const flexible = { id: "flex", name: "Flexible" };
  const lanes = [...days, flexible];
  const laneOf = (q) => q.weeklyTarget == null ? q.day : flexible.id;
  const weeklyExp = (q) => Number(q.exp) * completions(q);
  const limit = 1_000_000;
  const capacity = 500;
  const number = new Intl.NumberFormat();
  const date = new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: "UTC",
  });
  const showDate = (iso) => date.format(new Date(`${iso}T00:00:00Z`));
  const validNumber = (value) => /^\d+$/.test(value) && Number(value) <= limit;
  const validTitle = (value) => value.length > 0 && [...value].length <= 200;
  const tabs = new AbortController();
  let baseline, draft, live, busy, stale, dragged, refreshAfterRequest;
  const quickText = new Map();

  function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (key === "text") node.textContent = value;
      else node.setAttribute(key, value);
    }
    node.append(...children);
    return node;
  }

  function button(text, action, attrs = {}) {
    const node = el("button", { type: "button", text, ...attrs });
    node.addEventListener("click", action);
    return node;
  }

  function numeric(label, value, attrs = {}) {
    const input = el("input", {
      type: "text",
      inputmode: "numeric",
      "aria-label": label,
      ...attrs,
    });
    input.value = value;
    return input;
  }

  const title = el("h2", {
    id: "planner-title",
    tabindex: "-1",
    text: "Weekly planner",
  });
  const scope = el("p", { class: "planner-scope" });
  const state = el("span", { class: "planner-state", role: "status" });
  const alert = el("p", { class: "planner-alert", role: "alert" });
  const feedback = el("p", { class: "planner-feedback", role: "status" });
  const budget = numeric("EXP budget", "", { id: "planner-budget" });
  const split = button("Preview split", previewSplit, { id: "planner-split" });
  let previousSplit;
  const undo = button("Undo split", () => {
    for (const [quest, exp] of previousSplit) quest.exp = exp;
    previousSplit = null;
    render();
    feedback.textContent = "Previous EXP restored.";
  }, { id: "planner-undo" });
  const meter = el("div", { class: "planner-meter" });
  const ledger = el(
    "div",
    { class: "planner-ledger" },
    el(
      "div",
      { class: "planner-budget" },
      el("label", { for: budget.id, text: "EXP budget" }),
      budget,
      split,
      undo,
    ),
    meter,
  );
  const gap = el("p", { class: "planner-gap" });
  const help = el("p", {
    class: "planner-help",
    text: "Enter to add · Paste one title per line · ⋯ to edit or drag",
  });
  const board = el("div", { class: "planner-board" });
  const reload = button("Reload plan", reloadPlan, { id: "planner-reload" });
  const view = button("View this week", toggleLive, { id: "planner-view" });
  const discard = button("Discard scheduled plan", discardPending, {
    id: "planner-discard",
  });
  const immediate = button("Apply this week…", () => save(true), {
    id: "planner-immediate",
  });
  const schedule = button("Save for next week", () => save(false), {
    id: "planner-save",
    class: "planner-primary",
  });
  const actions = el(
    "div",
    { class: "planner-actions" },
    schedule,
    view,
    reload,
    discard,
    immediate,
  );
  const controls = el(
    "fieldset",
    { class: "planner-controls" },
    actions,
    ledger,
    gap,
    help,
    feedback,
    board,
  );
  const dialog = el("dialog", {
    class: "planner-dialog",
    "aria-labelledby": "planner-dialog-title",
  });
  root.setAttribute("role", "region");
  root.setAttribute("aria-labelledby", title.id);
  root.replaceChildren(
    el("header", { class: "planner-head" }, title, state, scope),
    alert,
    controls,
    dialog,
  );
  budget.addEventListener("input", () => {
    draft.budget = budget.value;
    update();
  });

  function payload(plan = draft) {
    return {
      budget: Number(plan.budget),
      quests: plan.quests.map((q) => ({ ...q, exp: Number(q.exp) })),
    };
  }

  function changed() {
    return draft &&
      (!validNumber(draft.budget) ||
        draft.quests.some((q) => !validNumber(q.exp)) ||
        JSON.stringify(payload()) !== baseline);
  }

  function waitingToAdd() {
    return [...quickText.values()].some((value) => value.trim());
  }

  function dirty() {
    return changed() || waitingToAdd() || dialog.open;
  }

  function unload(event) {
    event.preventDefault();
    event.returnValue = true;
  }

  function update() {
    const plan = live ?? draft;
    const editing = plan && !live;
    const unsaved = dirty();
    const pending = draft?.pending;
    const ready = editing && validNumber(plan.budget) &&
      plan.quests.every((q) => validNumber(q.exp));
    const blocked = !ready || waitingToAdd() || stale;
    const liveDetails = document.getElementById("quests-panel");
    if (liveDetails && !liveDetails.contains(root)) {
      liveDetails.inert = Boolean(pending || unsaved);
    }
    const settings = document.getElementById("settings-form");
    if (settings) settings.inert = Boolean(unsaved);
    if (unsaved) globalThis.addEventListener("beforeunload", unload);
    else globalThis.removeEventListener("beforeunload", unload);
    controls.disabled = busy;
    root.setAttribute("aria-busy", String(busy));
    state.textContent = busy
      ? "Working…"
      : stale
      ? "Out of date"
      : unsaved
      ? "Unsaved changes"
      : pending
      ? "Scheduled"
      : "";
    view.hidden = !pending && !live;
    view.textContent = live ? "Back to plan" : "View this week";
    discard.hidden = !editing || !pending;
    discard.disabled = stale;
    reload.textContent = plan ? "Reload plan" : "Retry";
    immediate.hidden = schedule.hidden = !editing;
    immediate.disabled = blocked || (!unsaved && !pending);
    schedule.disabled = blocked || !unsaved;
    undo.hidden = !editing || !previousSplit;
    split.disabled = !ready || !plan.quests.length;
    help.hidden = !editing;
    ledger.hidden = gap.hidden = !plan;
    if (!plan) return;

    const sums = Object.fromEntries(lanes.map(({ id }) => [id, 0]));
    const invalidLanes = new Set();
    for (const q of plan.quests) {
      if (validNumber(q.exp)) sums[laneOf(q)] += weeklyExp(q);
      else invalidLanes.add(String(laneOf(q)));
    }
    const allocated = Object.values(sums).reduce(
      (total, exp) => total + exp,
      0,
    );
    const invalidExp = invalidLanes.size > 0;
    const left = Number(plan.budget) - allocated;
    budget.setAttribute("aria-invalid", String(!validNumber(plan.budget)));
    meter.replaceChildren(
      stat("Allocated", invalidExp ? "–" : number.format(allocated)),
      stat(
        left < 0 ? "Over budget" : "Remaining",
        invalidExp || !validNumber(plan.budget)
          ? "–"
          : number.format(Math.abs(left)),
        left < 0,
      ),
      stat("Weekly goal", number.format(plan.goal)),
    );
    for (const section of board.children) {
      const lane = section.dataset.day;
      section.firstElementChild.lastElementChild.textContent = `${
        invalidLanes.has(lane) ? "–" : number.format(sums[lane])
      } EXP`;
    }
    const short = plan.goal - allocated;
    gap.textContent = invalidExp || !validNumber(plan.budget)
      ? "Enter whole EXP amounts from 0 to 1,000,000."
      : waitingToAdd() && editing
      ? "Press Enter to add the typed quests, or clear them before saving."
      : short > 0
      ? `Goal unreachable with this plan: ${
        number.format(short)
      } EXP short even if every quest is completed.`
      : "";
  }

  function stat(label, value, warning = false) {
    return el(
      "div",
      { class: warning ? "planner-stat planner-over" : "planner-stat" },
      el("span", { text: label }),
      el("strong", { text: value }),
    );
  }

  function render() {
    const plan = live ?? draft;
    if (plan) {
      scope.textContent = live
        ? `Live · Week of ${showDate(plan.monday)} · Read only`
        : `${plan.pending ? "Scheduled from" : "Plan for"} ${
          showDate(plan.nextMonday)
        } · This week stays live`;
      budget.value = plan.budget;
      budget.readOnly = Boolean(live);
      split.hidden = Boolean(live);
      board.replaceChildren(...lanes.map(laneSection));
    }
    update();
  }

  function laneSection({ id, name }) {
    const rows = el(
      "ol",
      { class: "planner-rows" },
      ...laneQuests(id).map(row),
    );
    const section = el(
      "section",
      {
        class: id === flexible.id ? "planner-day planner-flex" : "planner-day",
        "data-day": id,
        "aria-labelledby": `planner-day-${id}`,
      },
      el(
        "header",
        { class: "planner-day-head" },
        el("h3", { id: `planner-day-${id}`, text: name }),
        el("span"),
      ),
      rows,
    );
    if (!live) {
      const add = el("input", {
        class: "planner-add",
        type: "text",
        autocomplete: "off",
        enterkeyhint: "done",
        placeholder: "+ Quest",
        "aria-label": id === flexible.id
          ? "New flexible quest"
          : `New quest on ${name}`,
      });
      add.value = quickText.get(id) ?? "";
      add.addEventListener("input", () => {
        quickText.set(id, add.value);
        update();
      });
      add.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || event.isComposing) return;
        event.preventDefault();
        addQuests(id, add.value);
      });
      add.addEventListener("paste", (event) => {
        const lines = event.clipboardData?.getData("text") ?? "";
        if (!/[\r\n]/.test(lines)) return;
        event.preventDefault();
        if (
          add.value.slice(0, add.selectionStart).trim() ||
          add.value.slice(add.selectionEnd).trim()
        ) {
          feedback.textContent =
            "Clear or select the typed title before pasting multiple quests.";
          return;
        }
        addQuests(id, lines);
      });
      section.append(add);
      section.addEventListener("dragover", (event) => {
        if (!dragged) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        clearDropMarks();
        const target = event.target.closest(".planner-row");
        if (
          target &&
          Number(target.dataset.quest) === draft.quests.indexOf(dragged)
        ) return;
        (target ?? section).dataset.drop = target && after(event, target)
          ? "after"
          : "before";
      });
      section.addEventListener("dragleave", (event) => {
        if (!section.contains(event.relatedTarget)) clearDropMarks();
      });
      section.addEventListener("drop", (event) => {
        if (!dragged) return;
        event.preventDefault();
        const target = event.target.closest(".planner-row");
        const q = dragged;
        dragged = null;
        clearDropMarks();
        const anchor = target
          ? draft.quests[Number(target.dataset.quest)]
          : null;
        if (
          anchor !== q &&
          (anchor || laneOf(q) !== id || laneQuests(id).at(-1) !== q)
        ) {
          place(q, id, anchor, !anchor || after(event, target));
          showChange(q, `${q.title} moved to ${name}.`);
        }
      });
    } else if (!rows.children.length) {
      section.append(el("p", { class: "planner-empty", text: "No quests" }));
    }
    return section;
  }

  function laneQuests(lane) {
    return (live ?? draft).quests.filter((q) => laneOf(q) === lane);
  }

  function after(event, node) {
    const rect = node.getBoundingClientRect();
    return event.clientY > rect.top + rect.height / 2;
  }

  function clearDropMarks() {
    board.querySelectorAll("[data-drop]").forEach((node) =>
      node.removeAttribute("data-drop")
    );
  }

  function row(q) {
    const label = el("span", { class: "planner-quest-title", text: q.title });
    const card = el("li", { class: "planner-row" }, label);
    const lock = q.pinned
      ? el("span", {
        class: "planner-lock",
        title: "Locked for split",
        "aria-label": "Locked for split",
        text: "◆",
      })
      : "";
    const flex = q.weeklyTarget != null;
    const frequency = flex
      ? el("span", {
        class: "planner-frequency",
        text: `${q.weeklyTarget}×/week`,
      })
      : "";
    const unit = flex ? "EXP each" : "EXP";
    if (live) {
      card.append(
        el(
          "div",
          { class: "planner-row-tools" },
          frequency,
          el("span", { text: `${number.format(q.exp)} ${unit}` }),
          lock,
        ),
      );
      return card;
    }
    card.dataset.quest = draft.quests.indexOf(q);
    const exp = numeric(
      `${flex ? "EXP per completion" : "EXP"} for ${q.title}`,
      q.exp,
      {
        class: "planner-exp",
        "aria-invalid": String(!validNumber(q.exp)),
      },
    );
    exp.addEventListener("input", () => {
      previousSplit = null;
      q.exp = exp.value;
      exp.setAttribute("aria-invalid", String(!validNumber(exp.value)));
      update();
    });
    const edit = button("⋯", () => editQuest(q, edit), {
      class: "planner-edit",
      "aria-label": `Edit ${q.title}`,
      title: "Edit or drag to move",
      draggable: "true",
    });
    edit.addEventListener("dragstart", (event) => {
      if (busy) {
        event.preventDefault();
        return;
      }
      dragged = q;
      event.dataTransfer.setData("text/plain", q.title);
      event.dataTransfer.effectAllowed = "move";
    });
    edit.addEventListener("dragend", () => {
      dragged = null;
      clearDropMarks();
    });
    card.append(
      el(
        "div",
        { class: "planner-row-tools" },
        frequency,
        flex ? el("label", { class: "planner-exp-unit" }, exp, unit) : exp,
        lock,
        edit,
      ),
    );
    return card;
  }

  function addQuests(lane, text) {
    const titles = text.split(/\r\n|\n|\r/).map((line) => line.trim()).filter(
      Boolean,
    );
    if (!titles.length) return;
    if (!titles.every(validTitle)) {
      feedback.textContent =
        "No quests added. Each title can have up to 200 characters.";
      return;
    }
    if (draft.quests.length + titles.length > capacity) {
      feedback.textContent =
        "No quests added. The plan can hold up to 500 quests.";
      return;
    }
    for (const title of titles) {
      place({
        id: null,
        sourceId: null,
        title,
        day: 0,
        weeklyTarget: null,
        exp: "0",
        weight: 1,
        pinned: false,
      }, lane);
    }
    quickText.delete(lane);
    render();
    board.querySelector(`[data-day="${lane}"] .planner-add`).focus();
    feedback.textContent = titles.length === 1
      ? "Quest added to draft."
      : `${titles.length} quests added to draft.`;
  }

  function place(q, lane, anchor = null, after = true) {
    const list = draft.quests;
    const old = list.indexOf(q);
    if (old >= 0) list.splice(old, 1);
    anchor ??= laneQuests(lane).at(-1);
    if (lane === flexible.id) {
      q.weeklyTarget ??= 1;
    } else {
      if (old >= 0 && q.weeklyTarget != null) previousSplit = null;
      q.weeklyTarget = null;
      q.day = lane;
    }
    list.splice(
      anchor ? list.indexOf(anchor) + Number(after) : list.length,
      0,
      q,
    );
  }

  function showChange(q, message) {
    render();
    const index = draft.quests.indexOf(q);
    (board.querySelector(`[data-quest="${index}"] .planner-edit`) ??
      board.querySelector(`[data-day="${laneOf(q)}"] .planner-add`)).focus();
    feedback.textContent = message;
  }

  function editQuest(q, opener) {
    const heading = el("h3", {
      id: "planner-dialog-title",
      text: "Edit quest",
    });
    const name = el("input", {
      type: "text",
      required: "",
      autocomplete: "off",
    });
    name.value = q.title;
    const lane = select("Move to", lanes.map((d) => [d.id, d.name]), laneOf(q));
    const target = select(
      "Completions per week",
      Array.from({ length: 7 }, (_, i) => [i + 1, i + 1]),
      completions(q),
    );
    target.input.id = "planner-weekly-target";
    const position = select("Position", [], 0);
    const weight = select("Split weight", [
      [1, "1 · Light"],
      [2, "2 · Medium"],
      [3, "3 · Heavy"],
    ], q.weight);
    const pinned = el("input", { type: "checkbox" });
    pinned.checked = q.pinned;
    const copies = days.map((d) => {
      const input = el("input", { type: "checkbox", value: d.id });
      return { input, label: el("label", {}, input, d.name.slice(0, 3)) };
    });
    const copyLegend = el("legend");
    const error = el("p", { class: "planner-alert", role: "alert" });
    const apply = el("button", {
      type: "submit",
      class: "planner-primary",
      text: "Keep edits",
    });
    const form = el(
      "form",
      { class: "planner-dialog-form" },
      heading,
      el("label", {}, "Title", name),
      el(
        "div",
        { class: "planner-dialog-fields" },
        lane.label,
        position.label,
        weight.label,
      ),
      target.label,
      el("label", { class: "planner-check" }, pinned, "Lock EXP during split"),
      el(
        "fieldset",
        { class: "planner-copy" },
        copyLegend,
        ...copies.map((c) => c.label),
      ),
      error,
      el(
        "div",
        { class: "planner-dialog-actions" },
        button("Remove quest", () => {
          previousSplit = null;
          draft.quests.splice(draft.quests.indexOf(q), 1);
          dialog.close();
          showChange(q, "Quest removed from draft.");
        }, { class: "planner-remove" }),
        button("Cancel", () => dialog.close()),
        apply,
      ),
    );
    function destinationLane() {
      return lane.input.value === flexible.id
        ? flexible.id
        : Number(lane.input.value);
    }
    function updatePositions() {
      const destination = destinationLane();
      target.label.hidden = destination !== flexible.id;
      copyLegend.textContent = target.label.hidden
        ? "Duplicate to"
        : "Duplicate as fixed on";
      const others = laneQuests(destination).filter((other) => other !== q);
      position.input.replaceChildren(
        ...Array.from({ length: others.length + 1 }, (_, i) =>
          el("option", {
            value: i,
            text: i === 0
              ? "First"
              : i === others.length
              ? "Last"
              : `#${i + 1}`,
          })),
      );
      position.input.value = destination === laneOf(q)
        ? laneQuests(destination).indexOf(q)
        : others.length;
    }
    function selectedDays() {
      return copies.filter(({ input }) => input.checked).map(({ input }) =>
        Number(input.value)
      );
    }
    for (const { input } of copies) {
      input.addEventListener("change", () => {
        apply.textContent = selectedDays().length
          ? "Keep edits & duplicate"
          : "Keep edits";
      });
    }
    lane.input.addEventListener("change", updatePositions);
    updatePositions();
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const destinations = selectedDays();
      const title = name.value.trim();
      if (!validTitle(title)) {
        error.textContent = "Title must have 1–200 characters.";
        name.focus();
        return;
      }
      if (draft.quests.length + destinations.length > capacity) {
        error.textContent = "The plan can hold up to 500 quests.";
        return;
      }
      previousSplit = null;
      Object.assign(q, {
        title,
        weight: Number(weight.input.value),
        pinned: pinned.checked,
      });
      const destination = destinationLane();
      const index = Number(position.input.value);
      if (
        destination !== laneOf(q) ||
        index !== laneQuests(destination).indexOf(q)
      ) {
        const anchor = laneQuests(destination).filter((other) =>
          other !== q
        )[index];
        place(q, destination, anchor, !anchor);
      }
      if (destination === flexible.id) {
        q.weeklyTarget = Number(target.input.value);
      }
      for (const day of destinations) {
        place({ ...q, id: null, sourceId: q.id ?? q.sourceId }, day);
      }
      dialog.close();
      showChange(
        q,
        destinations.length
          ? `Quest duplicated to ${destinations.length} ${
            destinations.length === 1 ? "day" : "days"
          }.`
          : "Quest updated in draft.",
      );
    });
    dialog.replaceChildren(form);
    dialog.addEventListener("close", () => {
      if (opener.isConnected) opener.focus();
      update();
    }, { once: true });
    dialog.showModal();
    name.select();
    update();
  }

  function select(label, options, value) {
    const input = el(
      "select",
      {},
      ...options.map(([value, text]) => el("option", { value, text })),
    );
    input.value = value;
    return { input, label: el("label", {}, label, input) };
  }

  function previewSplit() {
    const unlocked = draft.quests.filter((q) => !q.pinned);
    const locked = draft.quests.reduce(
      (sum, q) => sum + (q.pinned ? weeklyExp(q) : 0),
      0,
    );
    const free = Number(draft.budget) - locked;
    if (free < 0) {
      feedback.textContent =
        "Locked EXP exceeds the budget. Raise the budget or unlock quests before splitting.";
      return;
    }
    if (!unlocked.length) {
      feedback.textContent = free === 0
        ? "Budget already allocated. Every quest is locked."
        : "Every quest is locked. Unlock a quest to split the budget.";
      return;
    }
    const shares = splitExp(unlocked, free);
    if (!shares) {
      feedback.textContent =
        "No exact split with these weekly targets. Change the budget or unlock another quest.";
      return;
    }
    previousSplit = unlocked.map((q) => [q, q.exp]);
    for (const { q, exp } of shares) q.exp = String(exp);
    render();
    feedback.textContent = "Split previewed in draft. Locked EXP unchanged.";
  }

  async function request(url, method = "GET", body) {
    const headers = {
      Accept: "application/json",
      "X-Timezone": Intl.DateTimeFormat().resolvedOptions().timeZone,
    };
    if (body) headers["Content-Type"] = "application/json";
    const response = await fetch(url, {
      method,
      headers,
      body: body && JSON.stringify(body),
      cache: "no-store",
    });
    const result = await response.json().catch(() => null);
    if (!response.ok || !result) {
      const error = new Error(
        typeof result?.error === "string"
          ? result.error
          : `Plan request failed (${response.status}).`,
      );
      error.status = response.status;
      throw error;
    }
    return result;
  }

  function accept(plan) {
    previousSplit = null;
    baseline = JSON.stringify(payload(plan));
    draft = {
      ...plan,
      budget: String(plan.budget),
      quests: plan.quests.map((q) => ({ ...q, exp: String(q.exp) })),
    };
    quickText.clear();
    live = null;
    stale = false;
    alert.textContent = "";
  }

  async function run(task, focus) {
    if (busy) return;
    busy = true;
    if (!stale) alert.textContent = "";
    feedback.textContent = "";
    update();
    try {
      await task();
    } catch (error) {
      stale ||= error.status === 409 || error.status === 412;
      alert.textContent = stale
        ? `${error.message} Reload the plan before saving. Your draft is still here.`
        : error.message;
    } finally {
      busy = false;
      render();
      if (focus) (focus.hidden || focus.disabled ? title : focus).focus();
      if (refreshAfterRequest) {
        refreshAfterRequest = false;
        externalChange();
      }
    }
  }

  function reloadPlan() {
    if (
      dirty() &&
      !globalThis.confirm("Reload the plan and lose your unsaved edits?")
    ) return;
    run(async () => {
      accept(await request(endpoint));
    }, reload);
  }

  function toggleLive() {
    if (live) {
      live = null;
      render();
      return;
    }
    run(async () => {
      live = await request(`${endpoint}?current=true`);
    }, view);
  }

  function save(now) {
    if (
      busy || stale || live || (now ? immediate.disabled : schedule.disabled)
    ) return;
    if (
      now &&
      !globalThis.confirm(
        `Replace the live plan for the week of ${showDate(draft.monday)}?${
          draft.pending ? " This also replaces the scheduled plan." : ""
        }`,
      )
    ) return;
    run(async () => {
      accept(
        await request(endpoint, "PUT", {
          revision: draft.revision,
          monday: draft.monday,
          immediate: now,
          ...payload(),
        }),
      );
      if (now) {
        globalThis.removeEventListener("beforeunload", unload);
        globalThis.location.reload();
      } else {
        feedback.textContent = `Saved for ${
          showDate(draft.nextMonday)
        }. This week was not changed.`;
      }
    }, now ? immediate : schedule);
  }

  function discardPending() {
    if (
      !draft.pending || busy || stale || live || !globalThis.confirm(
        `Discard the plan scheduled for ${
          showDate(draft.nextMonday)
        }? This week stays unchanged.${
          dirty() ? " Unsaved edits will also be lost." : ""
        }`,
      )
    ) return;
    run(async () => {
      accept(
        await request(endpoint, "DELETE", {
          revision: draft.revision,
          monday: draft.monday,
        }),
      );
      feedback.textContent =
        "Scheduled plan discarded. This week was not changed.";
    }, discard);
  }

  function externalChange() {
    if (!root.isConnected) {
      tabs.abort();
      globalThis.removeEventListener("beforeunload", unload);
      return;
    }
    if (busy) {
      refreshAfterRequest = true;
      return;
    }
    if (dirty()) {
      stale = true;
      alert.textContent =
        "Live quests or settings changed. Reload the plan before saving. Your draft is still here.";
      update();
    } else {
      run(async () => {
        accept(await request(endpoint));
      });
    }
  }

  document.addEventListener("plan-changed", externalChange, {
    signal: tabs.signal,
  });
  run(async () => {
    accept(await request(endpoint));
  });
}
