// Plain regression tests for bugs the UI fuzz test (ui-fuzz.spec.ts) found, as minimal cases.
import { copyFileSync, mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "@playwright/test";

test("a slow undo does not pull the cursor away from where the user clicked meanwhile", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions.xlsx");
  copyFileSync("testdata/styled-members.xlsx", file);
  page.on("dialog", (d) => void (d.type() === "prompt" ? d.accept(file) : d.dismiss()));
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  const scroller = page.locator("#scroller");
  const nameBox = page.locator("#name-box");
  await scroller.focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Leden 2026");

  // An edit in B3 to undo later.
  await nameBox.fill("B3");
  await nameBox.press("Enter");
  await page.keyboard.type("changed");
  await page.keyboard.press("Enter");
  await expect(nameBox).toHaveValue("B4");

  // The undo answers late (a big file); meanwhile the user moves to D7.
  // `held` resolves once the undo request is actually waiting, so `release` is never called
  // before the route handler has set it (on a slow CI runner the request can come late).
  let release = () => {};
  let markHeld = () => {};
  const held = new Promise<void>((done) => (markHeld = done));
  await page.route(/\/undo\?/, async (route) => {
    await new Promise<void>((done) => {
      release = done;
      markHeld();
    });
    await route.continue();
  });
  await page.keyboard.press("Control+z");
  await nameBox.fill("D7");
  await nameBox.press("Enter");
  await expect(nameBox).toHaveValue("D7");
  await held;
  const undone = page.waitForResponse(/\/undo\?/);
  release();
  await undone;
  await page.waitForFunction(() => (window as unknown as { __speedsheet: { state(): { callsInFlight: number } } }).__speedsheet.state().callsInFlight === 0);
  await expect(nameBox).toHaveValue("D7");
});

// Issue #28: "ik kan de kleuren van een cel niet wijzigen" (cell colors could not be changed).
test("the toolbar changes the fill and text color of the selected cells", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions-colors.xlsx");
  copyFileSync("testdata/styled-members.xlsx", file);
  page.on("dialog", (d) => void (d.type() === "prompt" ? d.accept(file) : d.dismiss()));
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  const scroller = page.locator("#scroller");
  const nameBox = page.locator("#name-box");
  await scroller.focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Leden 2026");

  type Hooks = { __speedsheet: { call(cmd: string, a: object): Promise<unknown>; state(): { callsInFlight: number } } };
  const styleOf = (row: number, col: number) =>
    page.evaluate(
      async ([row, col]) => {
        const h = (window as unknown as Hooks).__speedsheet;
        const block = (await h.call("get_cells", { sheet: 0, r0: row, c0: col, r1: row, c1: col })) as { styles: number[] };
        const st = (await h.call("get_styles", {})) as { styles: { fill?: number; color?: number }[] };
        return st.styles[block.styles[0]] ?? {};
      },
      [row, col],
    );
  const settled = () => page.waitForFunction(() => (window as unknown as Hooks).__speedsheet.state().callsInFlight === 0);

  // Select H20:I21 (empty cells below the table) and give them a fill from the palette.
  await nameBox.fill("H20");
  await nameBox.press("Enter");
  await page.keyboard.press("Shift+ArrowDown");
  await page.keyboard.press("Shift+ArrowRight");
  await page.locator('[data-cmd="fillColor"]').click();
  await page.locator('#popover .swatch[data-color="#00b050"]').click();
  await expect(page.locator("#popover")).toBeHidden();
  await settled();
  expect((await styleOf(19, 7)).fill).toBe(0x00b050);
  expect((await styleOf(20, 8)).fill).toBe(0x00b050);
  await expect(page.locator('[data-cmd="fillColor"] .color-bar')).toHaveCSS("background-color", "rgb(0, 176, 80)");

  // Text color, then "Automatic" takes it off again.
  await page.locator('[data-cmd="textColor"]').click();
  await page.locator('#popover .swatch[data-color="#c00000"]').first().click();
  await settled();
  expect((await styleOf(19, 7)).color).toBe(0xc00000);
  await page.locator('[data-cmd="textColor"]').click();
  await page.locator("#popover button", { hasText: "Automatic" }).click();
  await settled();
  expect((await styleOf(19, 7)).color).toBeUndefined();
  expect((await styleOf(19, 7)).fill).toBe(0x00b050);

  // Each color change is one undo step.
  await page.keyboard.press("Control+z");
  await settled();
  expect((await styleOf(19, 7)).color).toBe(0xc00000);
  await page.keyboard.press("Control+z");
  await settled();
  await page.keyboard.press("Control+z");
  await settled();
  const back = await styleOf(19, 7);
  expect([back.fill, back.color]).toEqual([undefined, undefined]);

  // Quick colors: Ctrl+2 fills with the second one (red at first), Ctrl+9 with the ninth,
  // Ctrl+0 takes fill and text color off.
  // (Undo put the cursor on H20 alone.)
  await page.keyboard.press("Control+2");
  await settled();
  expect((await styleOf(19, 7)).fill).toBe(0xff0000);
  await page.keyboard.press("Control+9");
  await settled();
  expect((await styleOf(19, 7)).fill).toBe(0x7030a0);
  await page.locator('[data-cmd="textColor"]').click();
  await page.locator('#popover .swatch[data-color="#0070c0"]').first().click();
  await settled();
  await page.keyboard.press("Control+0");
  await settled();
  const cleared = await styleOf(19, 7);
  expect([cleared.fill, cleared.color]).toEqual([undefined, undefined]);

  // The context menu offers the palette too, for the cell clicked.
  const box = (await page.locator("#scroller").boundingBox())!;
  const at = { x: box.x + 220, y: box.y + 160 };
  await page.mouse.click(at.x, at.y, { button: "right" });
  await page.keyboard.press("Escape");
  const { row, col } = await page.evaluate(() => (window as unknown as { __speedsheet: { state(): { active: { row: number; col: number } } } }).__speedsheet.state().active);
  await page.keyboard.press("Control+2");
  await settled();
  expect((await styleOf(row, col)).fill).toBe(0xff0000);
  await page.mouse.click(at.x, at.y, { button: "right" });
  await page.locator("#popover button", { hasText: "Fill color…" }).click();
  await page.locator("#popover button", { hasText: "No fill" }).click();
  await settled();
  expect((await styleOf(row, col)).fill).toBeUndefined();
});

// A DPIA questionnaire from Tom (2026-11-30): its "Ja / Nee" check boxes did not show, the bold
// words inside the questions were plain, and rows Excel had fitted to wrapped text were one line
// high, which cut the text off.
test("a questionnaire shows its check boxes, ticks them with a click and undoes that", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions-form.xlsx");
  copyFileSync("testdata/form-checkboxes.xlsx", file);
  page.on("dialog", (d) => void (d.type() === "prompt" ? d.accept(file) : d.dismiss()));
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  const scroller = page.locator("#scroller");
  const nameBox = page.locator("#name-box");
  await scroller.focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Vragenlijst");

  type Box = { index: number; label: string; state: number; x: number; y: number; w: number; h: number };
  type Hooks = {
    __speedsheet: {
      state(): { callsInFlight: number; pendingDraw: boolean; checkboxes: Box[] };
      call(cmd: string, a: object): Promise<unknown>;
    };
  };
  const boxes = async () => {
    await page.waitForFunction(() => {
      const st = (window as unknown as Hooks).__speedsheet.state();
      return st.callsInFlight === 0 && !st.pendingDraw;
    });
    return page.evaluate(() => (window as unknown as Hooks).__speedsheet.state().checkboxes);
  };
  await expect.poll(async () => (await boxes()).map((b) => `${b.label}${b.state}`).join(" ")).toBe("Ja1 Nee0 Ja0 Nee0 Ja1 Nee0 Ja0 Nee0");

  // Click "Nee" of the first question: it ticks, and the selection stays on A1.
  const canvas = await scroller.boundingBox();
  const nee = (await boxes())[1];
  await page.mouse.click(canvas!.x + nee.x + 6, canvas!.y + nee.y + nee.h / 2);
  await expect.poll(async () => (await boxes())[1].state).toBe(1);
  await expect(nameBox).toHaveValue("A1");
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await boxes())[1].state).toBe(0);

  // The linked box (question 3) follows its cell F2.
  await nameBox.fill("F2");
  await nameBox.press("Enter");
  await page.keyboard.type("FALSE");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await boxes())[4].state).toBe(0);

  // Rich text reaches the grid, and the 60px rows from the file are kept.
  const block = (await page.evaluate(
    () => (window as unknown as Hooks).__speedsheet.call("get_cells", { sheet: 0, r0: 1, c0: 1, r1: 1, c1: 1 }),
  )) as { rich?: [number, { runs: { text: string; font?: { bold?: boolean } }[] }][] };
  expect(block.rich?.[0][1].runs[0]).toEqual({ text: "Doel: ", font: { bold: true, fontName: "Calibri", fontSize: 11 } });
  const layout = (await page.evaluate(() => (window as unknown as Hooks).__speedsheet.call("get_layout", { sheet: 0 }))) as {
    rowHeights: [number, number, number][];
  };
  expect(layout.rowHeights).toContainEqual([1, 4, 60]);
});

// Issue #24: with a filter on, typing an address in the name box went to the wrong row.
test("with a filter on, the name box goes to the sheet row it names", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions-namebox-filter.xlsx");
  copyFileSync("testdata/styled-members.xlsx", file);
  page.on("dialog", (d) => void (d.type() === "prompt" ? d.accept(file) : d.dismiss()));
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  const scroller = page.locator("#scroller");
  const nameBox = page.locator("#name-box");
  const state = () => page.evaluate(() => (window as unknown as { __speedsheet: { state(): { active: { row: number; col: number }; viewRows: number } } }).__speedsheet.state());
  await scroller.focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Leden 2026");

  // Filter Status (column I): hide "nieuw". Rows 1, 2, 3, 7, 11 and 15 stay.
  await nameBox.fill("I3");
  await nameBox.press("Enter");
  await page.mouse.click(900, 187, { button: "right" }); // I3 at the default 1280x720 viewport
  await page.getByText("Filter this column…").click();
  await page.locator("label", { hasText: /^nieuw/ }).locator("input").uncheck();
  await page.getByRole("button", { name: "Apply" }).click();
  // Wait for the filter: 6 rows are left (rows 1, 2, 3, 7, 11 and 15).
  await expect.poll(async () => (await state()).viewRows).toBe(6);
  await page.waitForFunction(() => (window as unknown as { __speedsheet: { state(): { callsInFlight: number } } }).__speedsheet.state().callsInFlight === 0);

  await nameBox.fill("H7");
  await nameBox.press("Enter");
  // View row 3 is sheet row 7 (rows 1, 2, 3, 7, ... are visible).
  await expect.poll(async () => (await state()).active).toEqual({ row: 3, col: 7 });
  await expect(nameBox).toHaveValue("H7");

  // H4 is hidden: say so and stay on H7, instead of going to the 4th visible row.
  await nameBox.fill("H4");
  await nameBox.press("Enter");
  await expect(page.locator("#toast")).toContainText("Row 4 is hidden by the filter");
  await expect(nameBox).toHaveValue("H7");
  expect((await state()).active).toEqual({ row: 3, col: 7 });
  // Typing right after that does not overwrite H7 (the issue: Safwan's 75% became 99%).
  await page.keyboard.type("0.99");
  await page.keyboard.press("Enter");
  const input = () => page.evaluate(() => (window as unknown as { __speedsheet: { call(c: string, a: object): Promise<unknown> } }).__speedsheet.call("get_input", { sheet: 0, row: 3, col: 7 }));
  await page.waitForFunction(() => (window as unknown as { __speedsheet: { state(): { callsInFlight: number } } }).__speedsheet.state().callsInFlight === 0);
  expect(await input()).toBe("0.75");
});

// UI fuzz seed 1515783139: a whole-column click on I makes I1 active, which is hidden inside the
// merged H1:J1; typing there must go into the merged cell, not fail (or hide the value in I1).
test("typing after selecting a column that crosses a merged cell goes into the merged cell", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions-merge-column.xlsx");
  copyFileSync("testdata/styled-members.xlsx", file);
  const dialogs: string[] = [];
  page.on("dialog", (d) => {
    if (d.type() === "prompt") void d.accept(file);
    else {
      dialogs.push(d.message());
      void d.dismiss();
    }
  });
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  await page.locator("#scroller").focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Leden 2026");

  await page.mouse.click(900, 87); // the header of column I at the default 1280x720 viewport
  await page.keyboard.type("New title");
  await page.keyboard.press("Enter");
  const input = (col: number) => page.evaluate((c) => (window as unknown as { __speedsheet: { call(c: string, a: object): Promise<unknown> } }).__speedsheet.call("get_input", { sheet: 0, row: 0, col: c }), col);
  await expect.poll(() => input(7)).toBe("New title");
  expect(await input(8)).toBe("");
  expect(dialogs).toEqual([]);
});

// Issue #37: "ik kan geen links openen als er een link in een cel staat" (links in cells could not
// be opened). Ctrl+click or "Open link" follows them; a plain click only selects.
test("Ctrl+click and the context menu open the link in a cell", async ({ page }) => {
  mkdirSync("target/e2e", { recursive: true });
  const file = resolve("target/e2e/regressions-links.xlsx");
  copyFileSync("testdata/styled-members.xlsx", file);
  page.on("dialog", (d) => void (d.type() === "prompt" ? d.accept(file) : d.dismiss()));
  // The browser build opens links with window.open: record them instead.
  await page.addInitScript(() => {
    const w = window as unknown as { opened: string[] };
    w.opened = [];
    window.open = (url?: string | URL) => {
      w.opened.push(String(url));
      return null;
    };
  });
  await page.goto("/");
  await page.waitForFunction(() => "__speedsheet" in window);
  type Hooks = { __speedsheet: { state(): { active: { row: number; col: number }; callsInFlight: number }; cellCenter(r: number, c: number): { x: number; y: number } } };
  const state = () => page.evaluate(() => (window as unknown as Hooks).__speedsheet.state());
  const center = (r: number, c: number) => page.evaluate(([r, c]) => (window as unknown as Hooks).__speedsheet.cellCenter(r, c), [r, c]);
  const opened = () => page.evaluate(() => (window as unknown as { opened: string[] }).opened);
  const settled = () => page.waitForFunction(() => (window as unknown as Hooks).__speedsheet.state().callsInFlight === 0);
  const scroller = page.locator("#scroller");
  const nameBox = page.locator("#name-box");
  await scroller.focus();
  await page.keyboard.press("Control+o");
  await expect(page.locator("#tabs")).toContainText("Leden 2026");

  await nameBox.fill("B20");
  await nameBox.press("Enter");
  await page.keyboard.type("https://example.com/b20");
  await page.keyboard.press("Enter");
  await page.keyboard.type('=HYPERLINK("#C5","to C5")');
  await page.keyboard.press("Enter");
  await page.keyboard.type("no link here");
  await page.keyboard.press("Enter");
  await settled();
  await expect.poll(async () => (await state()).active).toEqual({ row: 22, col: 1 });

  // A plain click selects the link cell, hovering it tells how to open it.
  const b20 = await center(19, 1);
  await page.mouse.click(b20.x, b20.y);
  await expect.poll(async () => (await state()).active).toEqual({ row: 19, col: 1 });
  await expect(scroller).toHaveAttribute("title", /click to open the link/);
  expect(await opened()).toEqual([]);

  await page.keyboard.down("Control");
  await page.mouse.click(b20.x, b20.y);
  await page.keyboard.up("Control");
  await expect.poll(opened).toEqual(["https://example.com/b20"]);

  // A link to a place in the workbook goes there.
  const b21 = await center(20, 1);
  await page.keyboard.down("Control");
  await page.mouse.click(b21.x, b21.y);
  await page.keyboard.up("Control");
  await expect.poll(async () => (await state()).active).toEqual({ row: 4, col: 2 });
  await expect(nameBox).toHaveValue("C5");

  // The context menu offers "Open link" on a link only.
  await nameBox.fill("B20");
  await nameBox.press("Enter");
  await settled();
  const b20again = await center(19, 1);
  await page.mouse.click(b20again.x, b20again.y, { button: "right" });
  await page.getByText("Open link").click();
  await expect.poll(opened).toEqual(["https://example.com/b20", "https://example.com/b20"]);
  const b19 = await center(18, 1);
  await page.mouse.click(b19.x, b19.y, { button: "right" });
  await expect(page.getByText("Clear contents")).toBeVisible();
  await expect(page.getByText("Open link")).toHaveCount(0);
});
