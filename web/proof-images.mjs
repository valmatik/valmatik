import { readFileSync, writeFileSync } from "node:fs";
import { chromium } from "playwright";
const browser = await chromium.launch({
  executablePath: process.env.CHROME_PATH,
});
try {
  const page = await browser.newPage();
  for (const name of ["lean", "kani"]) {
    const svg = readFileSync(
      "../target/" + name + "-verification.svg",
      "base64",
    );
    for (const scale of [1, 2]) {
      const bytes = await page.evaluate(
        async ({ svg, scale }) => {
          const img = new Image();
          img.src = "data:image/svg+xml;base64," + svg;
          await img.decode();
          const canvas = document.createElement("canvas");
          canvas.width = 1080 * scale;
          canvas.height = 1180 * scale;
          canvas
            .getContext("2d")
            .drawImage(img, 0, 0, canvas.width, canvas.height);
          return canvas
            .toDataURL("image/webp", scale === 1 ? 0.84 : 0.94)
            .split(",")[1];
        },
        { svg, scale },
      );
      const suffix = scale === 1 ? "-preview" : "-verification";
      writeFileSync(
        "../assets/charts/" + name + suffix + ".webp",
        Buffer.from(bytes, "base64"),
      );
    }
  }
} finally {
  await browser.close();
}
