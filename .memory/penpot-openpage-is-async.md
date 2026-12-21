---
name: penpot-openpage-is-async
description: Penpot plugin API `penpot.openPage()` is async; awaiting it is required before reading or writing shapes on the target page.
type: gotcha
---

# `penpot.openPage()` is async

`penpot.openPage(page)` returns a Promise. Calling it without `await` leaves
`penpot.currentPage` on the previously open page, so a "page-scoped" read or write
silently hits the wrong page — no error, just wrong data.

**Why:** Penpot's plugin runtime schedules the page switch; the MCP `execute_code`
transport returns as soon as the snippet's synchronous part finishes.

**How to apply:** wrap the whole navigation + operation in one awaited async body:

```js
return (async () => {
  const pg = penpot.currentFile.pages.find(p => p.name === "DIW P5");
  if (!pg) throw new Error("page not found: DIW P5");
  await penpot.openPage(pg);
  // ... read or write here
})();
```

Never trust a page-scoped assertion unless the JS awaited the navigation.
`penpot.createPage()` does not need this: it returns the page object directly.

**Related:** [[penpot-mcp-token-rotation]]
