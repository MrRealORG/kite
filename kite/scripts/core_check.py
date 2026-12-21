"""Run the real Rust APK loader against pinned F-Droid builds and exercise the UI in Chromium.

Run from kite/ after cargo build --manifest-path core/Cargo.toml --example probe.
Provide a directory containing the catalog APK filenames or use --download.
"""
from pathlib import Path
from urllib.parse import urlparse
from urllib.request import urlopen
import argparse
import hashlib
import json
import os
import subprocess
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1]
probe = root / "core/target/debug/examples" / ("probe.exe" if os.name == "nt" else "probe")


def apk_for(item, args):
    path = args.directory / item["file"]
    if not path.exists() and args.download:
        path.parent.mkdir(parents=True, exist_ok=True)
        with urlopen("https://f-droid.org/repo/" + item["file"], timeout=60) as reply:
            data = reply.read(item["size"] + 1)
        if hashlib.sha256(data).hexdigest() != item["sha256"]:
            raise ValueError("Unexpected download")
        path.write_bytes(data)
    return path


def exercise(page, package):
    if package == "org.asafonov.blockbuster":
        page.keyboard.press("Enter")
        paddle = page.locator("#hero")
        paddle.wait_for()
        x = paddle.bounding_box()["x"]
        page.keyboard.press("ArrowRight")
        page.wait_for_function("x => document.querySelector('#hero').getBoundingClientRect().x > x", arg=x)
        page.keyboard.press("Space")
    elif package == "org.asafonov.accelerace":
        car = page.locator("#main_car")
        page.wait_for_timeout(700)
        x = car.bounding_box()["x"]
        page.keyboard.press("a")
        page.wait_for_function("x => document.querySelector('#main_car').getBoundingClientRect().x < x", arg=x)
    elif package == "io.github.lufte.lona":
        page.locator("#start").click()
        page.wait_for_url("**/game.html*")
        page.wait_for_function("typeof centers !== 'undefined' && centers.length > 0")
        direction = page.evaluate("centers[centers.length - 1].direction")
        page.keyboard.press("Space")
        assert page.evaluate("centers[centers.length - 1].direction") == -direction
    elif package == "io.github.lunchwine.spacetraderclassic":
        page.locator("[data-start-commander]").click()
        page.locator("#new-commander-name").fill("KITE")
        for skill in ("pilot", "fighter", "trader", "engineer"):
            for _ in range(4):
                page.locator(f'[data-skill="{skill}"][data-step="1"]').click()
        page.locator("[data-create-commander]").click()
        page.locator("#new-commander-name").wait_for(state="hidden")
        page.wait_for_timeout(350)
        assert 'System Info' in page.locator('body').inner_text()
    elif package == "dudeofx.eval":
        for expr, result in [("2+3*4", "14"), ("sqrt(25)", "5"), ("3.5/2", "1.75"), ("4^2", "16"), ("(10+3)*2", "26"), ("2+", "Check expression")]:
            page.locator("input").fill(expr)
            page.keyboard.press("Enter")
            page.wait_for_function("x => document.querySelector('output').textContent === x", arg=result)
        page.locator("button", has_text="AC").click()
        for key in ["9", "×", "8", "="]:
            page.get_by_role("button", name=key, exact=True).click()
        page.wait_for_function("() => document.querySelector('output').textContent === '72'")
    elif package == "tk.al54.dev.badpixels":
        page.locator("button").click()
        page.locator("main").wait_for(state="hidden")
        for rgb in ["255, 0, 0","0, 255, 0","0, 0, 255","0, 255, 255","255, 0, 255","255, 255, 0","255, 255, 255","0, 0, 0"]:
            page.keyboard.press("Space")
            page.wait_for_function("x => document.body.style.backgroundColor === 'rgb('+x+')'", arg=rgb)
    elif package == "nl.hansdezwart.bgclock":
        if not page.locator("#sheet.on").count():
            page.locator("#settings").click()
        page.locator("#t-split").click()
        assert page.locator("#t-split").get_attribute("aria-checked") == "true"
        page.locator("#done").click()
    else:
        raise AssertionError("Add an input test for " + package)


def test(browser, item, apk, interaction=exercise):
    with subprocess.Popen([probe, apk], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        def read(key):
            proc.stdin.write((key + "\n").encode())
            proc.stdin.flush()
            length, mime = proc.stdout.readline().decode().strip().split(" ", 1)
            return mime, proc.stdout.read(int(length))

        policy = read("policy")[1].decode()

        def route(request):
            url = urlparse(request.request.url)
            if url.hostname != "kitegame.localhost":
                return request.abort()
            mime, body = read(url.path)
            if mime == "missing":
                return request.abort()
            request.fulfill(body=body, content_type=mime, headers={
                "Content-Security-Policy": policy,
                "X-Content-Type-Options": "nosniff",
            })

        errors = []
        page = browser.new_page(viewport={"width": 480, "height": 760})
        page.set_default_timeout(5500)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("**/*", route)
        page.add_init_script(read("controls")[1].decode())
        page.goto("http://kitegame.localhost/index.html")
        interaction(page, item["id"])
        page.close()
        assert not errors, errors
        print("PASS", item["name"], item["version"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--download", action="store_true")
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("KITE_CHROME"))
        for item in json.loads((root / "src/catalog.json").read_text(encoding="utf-8")):
            if item.get("core"):
                test(browser, item, apk_for(item, args))
        browser.close()
