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
        await pg.click('[role=tab] >> text=Get apps'); await pg.wait_for_timeout(1200)
        await pg.screenshot(path=f'{OUT}/store-day.png')
        pp = await page(1040, 660, 'day')
        await pp.goto(B + '?mode=panel&demo=play'); await pp.wait_for_timeout(1500)
        await pp.click('[role=tab] >> text=Get apps'); await pp.wait_for_timeout(1200)
        await pp.screenshot(path=f'{OUT}/store-play.png')
        await pp.click('[role=tab] >> text=Apps'); await pp.wait_for_timeout(1500)
        await pp.click('.app >> nth=0', button='right'); await pp.wait_for_timeout(500)
        await pp.screenshot(path=f'{OUT}/app-menu.png')
        pq = await page(1040, 660, 'dusk')
        await pq.goto(B + '?mode=panel&demo=gpu'); await pq.wait_for_timeout(2600)
        await pq.screenshot(path=f'{OUT}/blocker-gpu.png')
        await pq.goto(B + '?mode=panel&demo=noimage'); await pq.wait_for_timeout(1500)
        await pq.click('text=Start Android'); await pq.wait_for_timeout(7500)
        await pq.screenshot(path=f'{OUT}/blocker-noimage.png')
        pe = await page(1040, 660, 'day')
        await pe.goto(B + '?mode=panel&noengine'); await pe.wait_for_timeout(2600)
        await pe.screenshot(path=f'{OUT}/get-android-drives.png')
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
