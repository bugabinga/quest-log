import { assertEquals } from "@std/assert";
import { splitExp } from "../../static/js/planner.js";
import { launchBrowser, newPage } from "./browser.ts";

Deno.test("Exact split distinguishes indivisibility from inconvenient rounding", () => {
  const flex = [{ weeklyTarget: 3, weight: 1 }, { weeklyTarget: 5, weight: 1 }];
  assertEquals(splitExp(flex, 7), null); // Coprime targets do not guarantee a small budget fits.
  const total = (
    quests: { weeklyTarget: number | null; weight: number }[],
    budget: number,
  ) =>
    splitExp(quests, budget)?.reduce(
      (sum: number, { exp, cost }: { exp: number; cost: number }) =>
        sum + exp * cost,
      0,
    );
  assertEquals(total(flex, 9), 9); // Exact solution requires reducing a rounded-down share.
  const mixed = [{ weeklyTarget: null, weight: 3 }, {
    weeklyTarget: 2,
    weight: 1,
  }];
  assertEquals(splitExp(mixed, 20)?.map(({ exp }: { exp: number }) => exp), [
    12,
    4,
  ]);
  assertEquals(total(mixed, 19), 19);
});

Deno.test({
  name:
    "Weekly draft edits fixed and flexible cards, copies and splits EXP without writing",
  sanitizeResources: false,
  sanitizeOps: false,
  async fn() {
    const browser = await launchBrowser();
    try {
      const page = await newPage(browser);
      await page.goto("http://localhost:3000/editor");
      await page.type("#password", "dev");
      await page.click(".auth-submit");
      const monday = '[data-day="1"] .planner-add';
      await page.waitForSelector(monday, { visible: true });
      const writes: string[] = [];
      page.on("request", (req) => {
        if (req.method() !== "GET" && req.url().includes("/editor/")) {
          writes.push(req.url());
        }
      });
      const prefix = crypto.randomUUID();
      await page.type(monday, prefix);
      await page.keyboard.press("Enter");
      assertEquals(
        await page.$eval(monday, (input) => input === document.activeElement),
        true,
      );
      await page.$eval(monday, (input, name) => {
        const data = new DataTransfer();
        data.setData("text/plain", `${name} A\n${name} B`);
        input.dispatchEvent(
          new ClipboardEvent("paste", {
            clipboardData: data,
            cancelable: true,
          }),
        );
      }, prefix);
      const edit = `.planner-edit[aria-label="Edit ${prefix}"]`;
      const exp = `.planner-exp[aria-label="EXP for ${prefix}"]`;
      await page.click(exp, { clickCount: 3 });
      await page.keyboard.type("13");
      await page.click(edit);
      await page.select(".planner-dialog-fields label:first-child select", "3");
      await page.click(".planner-check input");
      await page.click('.planner-copy input[value="5"]');
      await page.click('.planner-dialog-form button[type="submit"]');
      await page.waitForSelector(`[data-day="3"] ${edit}`);
      await page.waitForSelector(`[data-day="5"] ${edit}`);
      const lane = '[data-day="flex"]';
      const move = ".planner-dialog-fields label:first-child select";
      const target = "#planner-weekly-target";
      const keep = '.planner-dialog-form button[type="submit"]';
      await page.type(`${lane} .planner-add`, `${prefix} C`);
      await page.keyboard.press("Enter");
      const newCard = `.planner-edit[aria-label="Edit ${prefix} C"]`;
      await page.click(`${lane} ${newCard}`);
      await page.select(move, "1");
      await page.click(keep);
      await page.waitForSelector(`[data-day="1"] ${newCard}`);

      await page.click(`[data-day="3"] ${edit}`);
      await page.select(move, "flex");
      await page.select(target, "3");
      await page.click(keep);
      await page.waitForSelector(`${lane} ${edit}`);
      const multi = `.planner-edit[aria-label="Edit ${prefix} A"]`;
      await page.click(multi);
      await page.select(move, "flex");
      await page.select(target, "2");
      await page.click(keep);
      await page.waitForSelector(`${lane} ${multi}`);
      const frequencies = [[edit, "3×/week"], [multi, "2×/week"]];
      for (const [selector, frequency] of frequencies) {
        const badge =
          `${lane} .planner-row:has(${selector}) .planner-frequency`;
        assertEquals(
          await page.$eval(badge, (node) => node.textContent),
          frequency,
        );
      }
      await page.click("#planner-budget", { clickCount: 3 });
      await page.keyboard.type("101");
      const before = await page.$$eval(
        ".planner-exp",
        (nodes) => nodes.map((node) => (node as HTMLInputElement).value),
      );
      await page.click("#planner-split");
      const total = await page.$$eval(
        ".planner-row",
        (rows) =>
          rows.reduce((sum, row) => {
            const exp = row.querySelector<HTMLInputElement>(".planner-exp")!;
            const target = row.querySelector(".planner-frequency")?.textContent;
            return sum +
              Number(exp.value) * (target ? parseInt(target, 10) : 1);
          }, 0),
      );
      assertEquals(total, 101);
      for (
        const selector of [
          `[data-day="5"] ${exp}`,
          `${lane} .planner-exp[aria-label="EXP per completion for ${prefix}"]`,
        ]
      ) {
        assertEquals(
          await page.$eval(
            selector,
            (input) => (input as HTMLInputElement).value,
          ),
          "13",
        );
      }
      assertEquals(
        await page.$$eval(
          `[data-day="1"] .planner-quest-title`,
          (nodes, prefix) =>
            nodes.filter((node) => node.textContent?.startsWith(prefix)).map((
              node,
            ) => node.textContent),
          prefix,
        ),
        [`${prefix} B`, `${prefix} C`],
      );
      await page.click("#planner-undo");
      assertEquals(
        await page.$$eval(
          ".planner-exp",
          (nodes) => nodes.map((node) => (node as HTMLInputElement).value),
        ),
        before,
      );
      assertEquals(writes, []);
    } finally {
      await browser.close();
    }
  },
});
