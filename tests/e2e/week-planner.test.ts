import { assertEquals } from "@std/assert";
import { launchBrowser, newPage } from "./browser.ts";

Deno.test({
  name:
    "Weekly draft adds, moves, copies and splits EXP without changing live quests",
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
      await page.click("#planner-budget", { clickCount: 3 });
      await page.keyboard.type("101");
      const before = await page.$$eval(
        ".planner-exp",
        (nodes) => nodes.map((node) => (node as HTMLInputElement).value),
      );
      await page.click("#planner-split");
      const values = await page.$$eval(
        ".planner-exp",
        (inputs) =>
          inputs.map((input) => Number((input as HTMLInputElement).value)),
      );
      assertEquals(values.reduce((sum, value) => sum + value, 0), 101);
      assertEquals(
        await page.$$eval(
          exp,
          (inputs) => inputs.map((input) => (input as HTMLInputElement).value),
        ),
        ["13", "13"],
      );
      assertEquals(
        await page.$$eval(
          `[data-day="1"] .planner-quest-title`,
          (nodes, prefix) =>
            nodes.filter((node) => node.textContent?.startsWith(prefix)).map((
              node,
            ) => node.textContent),
          prefix,
        ),
        [`${prefix} A`, `${prefix} B`],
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
