"""Exercise non-catalog APKs through the same protocol as the Windows player."""
from core_check import test, root, sync_playwright, os
from pathlib import Path
import sys

def exercise(page, name):
    if name == "counter":
        page.get_by_text("0",exact=True).wait_for()
        for i in range(1,4):
            page.get_by_text("Count one").click()
            page.get_by_text(str(i),exact=True).wait_for()
        if out:=os.getenv("KITE_SHOTS"):
            page.screenshot(path=Path(out)/"Counter.png")
        page.reload()
        page.get_by_text("3",exact=True).wait_for()
        page.get_by_text("Reset",exact=True).click()
        page.get_by_text("0",exact=True).wait_for()
    elif name == "game":
        c=page.locator("canvas")
        c.wait_for()
        if out:=os.getenv("KITE_SHOTS"):
            page.screenshot(path=Path(out)/"Orbit.png")
        def check(x,y):
            page.wait_for_function("([x,y])=>document.querySelector('canvas').getContext('2d').getImageData(x,y,1,1).data[0]===255",arg=[x,y])
        check(240,380)
        page.keyboard.press("d")
        check(264,380)
        page.keyboard.press("a")
        check(240,380)
        page.keyboard.press("Space")
        page.wait_for_function("()=>document.querySelector('canvas').getContext('2d').getImageData(213,343,1,1).data[1]===230")
        page.keyboard.press("F2")
        c.click(position={"x":183,"y":343})
        page.keyboard.press("q")
        page.keyboard.press("q")
        check(183,343)
        page.wait_for_function("()=>document.querySelector('canvas').getContext('2d').getImageData(340,526,1,1).data[1]===230")
        c.click(position={"x":310,"y":526})
        check(310,526)
    elif name=="red":
        page.wait_for_function("()=>document.querySelector('main>div')?.style.backgroundColor==='rgb(255, 0, 0)'")
    else:
        raise AssertionError(name)

if __name__=="__main__":
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("KITE_CHROME"))
        for n in ("counter","game","red"):
            path=root/"core/target/samples"/(n+".apk")
            if n=="red":
                if len(sys.argv)<2:continue
                path=Path(sys.argv[1])
            test(browser,{"id":n,"name":n,"version":"local"},path,exercise)
        browser.close()
