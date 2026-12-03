# Screenshots of Kite with sample data (design check). Serve dist/ on :4173 first.
import asyncio, sys, json
from playwright.async_api import async_playwright
B = 'http://localhost:4173/'
OUT = sys.argv[1] if len(sys.argv) > 1 else '/tmp/shots'
def prefs(sky): return f"localStorage.setItem('kite.prefs', JSON.stringify({{sky:'{sky}', motion:'full'}}))"
async def main():
    async with async_playwright() as p:
        b = await p.chromium.launch()
        errs = []
        async def page(w, h, sky):
            pg = await b.new_page(viewport={'width': w, 'height': h})
            pg.on('pageerror', lambda e: errs.append(str(e)))
            await pg.add_init_script(prefs(sky))
            return pg
        pg = await page(1040, 660, 'day')
        await pg.goto(B + '?mode=panel'); await pg.wait_for_timeout(2600)
        await pg.screenshot(path=f'{OUT}/home-day.png')
        await pg.click('[role=tab] >> text=Settings'); await pg.wait_for_timeout(1200)
        await pg.screenshot(path=f'{OUT}/settings-day.png')
        pn = await page(1040, 660, 'night')
        await pn.goto(B + '?mode=panel'); await pn.wait_for_timeout(2600)
        await pn.screenshot(path=f'{OUT}/home-night.png')
        pd = await page(1040, 660, 'dusk')
        await pd.goto(B + '?mode=panel'); await pd.wait_for_timeout(2600)
        await pd.screenshot(path=f'{OUT}/home-dusk.png')
        ip = await page(440, 560, 'day')
        await ip.goto(B + '?mode=install'); await ip.wait_for_timeout(2300)
        await ip.screenshot(path=f'{OUT}/inst-progress.png')
        ep = await page(440, 560, 'night')
        await ep.goto(B + '?mode=install&demo=error'); await ep.wait_for_timeout(5500)
        await ep.screenshot(path=f'{OUT}/inst-error.png')
        print('errors', errs)
        await b.close()
asyncio.run(main())
