"""Exercise the built storefront using Playwright with a local dist folder."""
import os
from pathlib import Path
from urllib.parse import urlparse
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1] / 'dist'
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv('KITE_CHROME'))
    page = browser.new_page(viewport={'width':1280,'height':854})
    page.set_default_timeout(3500)
    errors = []
    page.on('pageerror', lambda e: errors.append(str(e)))
    def local(route):
        url = urlparse(route.request.url)
        file = (root / (url.path.strip('/') or 'index.html')).resolve()
        if url.hostname == 'kite.test' and file.is_relative_to(root):
            route.fulfill(path=file)
        else:
            route.abort()
    page.route('**/*', local)
    page.goto('http://kite.test/')
    def click(label):
        page.get_by_text(label,exact=True).first.click()
    def capture(name):
        if directory := os.getenv('KITE_SCREENSHOTS'):
            page.wait_for_timeout(1100)
            page.screenshot(path=Path(directory)/('KITE-'+name+'.png'))
    page.locator('.kt-get:enabled').first.wait_for()
    capture('Store')
    click('Play with Core')
    assert page.locator('.kt-info').count() == 4
    click("Block'Buster")
    page.get_by_text('Enter to start', exact=False).wait_for()
    page.keyboard.press('Escape')
    click('Games')
    assert page.locator('.kt-info').count() == 11
    page.keyboard.press('Control+k')
    page.keyboard.type('Fennec')
    assert page.locator('.kt-info').count() == 1
    click('Fennec')
    click('Save')
    click('Test with Lunaria')
    page.get_by_text('Choose lunaria.exe').wait_for()
    page.keyboard.press('Escape')
    page.reload()
    click('Saved')
    assert page.locator('.kt-info').count()==1
    click('Library')
    page.get_by_text('Your apps',exact=True).first.wait_for()
    capture('Library')
    click('Settings')
    click('Check graphics')
    page.get_by_text('Graphics detection needs the Windows build.').wait_for()
    click('KITE Store')
    page.set_viewport_size({'width':820,'height':540})
    assert page.locator('.kt-scroll').evaluate('(el)=>el.scrollWidth<=el.clientWidth')
    click('Test lab')
    page.keyboard.press('Escape')
    page.goto('http://kite.test/?noengine=1')
    click('Instant')
    assert page.locator('button[data-core=yes]:enabled').count() == 4
    page.goto('http://kite.test/?demo=gpu')
    click('Library')
    page.get_by_text('AndroidLite graphics failed').wait_for()
    assert not errors,errors
    browser.close()
    print('KITE store checks passed')
