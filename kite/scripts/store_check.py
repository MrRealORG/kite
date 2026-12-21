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
    page.locator('article').first.wait_for()
    capture('Discover')
    click('Expression Evaluator')
    click('Save')
    page.keyboard.press('Escape')
    click('Saved')
    assert page.locator('article').count() == 1
    click('Settings')
    click('Dark')
    click('off')
    click('Library')
    assert page.locator('.empty').count() == 1
    click('Discover')
    page.get_by_label("Next feature").click()
    capture('Dark')
    click('Browse games')
    assert page.locator('article').count()==4
    page.keyboard.press('Control+k')
    page.keyboard.type('clock')
    assert page.locator('article').count()==1
    page.keyboard.press('Escape')
    page.set_viewport_size({'width':820,'height':540})
    click('Discover')
    assert page.evaluate("document.querySelector('main').scrollWidth <= document.querySelector('main').clientWidth")
    page.locator('.action').first.click()
    assert "Windows version" in page.locator('dialog').inner_text()
    assert not errors,errors
    print("Store interactions passed")
    # Simulate the Windows IPC boundary, including the file association queue.
    page.add_init_script("""(()=>{
      const callbacks=[], events={}, installed=new Set()
      window.fire=(event,payload)=>callbacks[events[event]]({event,payload})
      window.__TAURI_INTERNALS__={
        metadata:{currentWindow:{label:'panel'},currentWebview:{label:'panel'}},
        transformCallback:f=>callbacks.push(f)-1,
        invoke:async(cmd,args)=>{
          if(cmd==='plugin:event|listen'){events[args.event]=args.handler;return args.handler}
          if(cmd==='pending')return ['clock.apk']
          if(cmd==='library')return [...installed]
          if(cmd==='pick_apk')return 'unknown.apk'
          if(cmd==='remove_app')return installed.delete(args.id)
          if(cmd==='import_apk'||cmd==='play'){
            if(args.path==='unknown.apk')throw Error('Unsupported APK')
            const id=args.id||(args.path==='clock.apk'?'nl.hansdezwart.bgclock':'tk.al54.dev.badpixels')
            installed.add(id);return id
          }
        }}
    })()""")
    page.reload()
    page.locator('nav button small').wait_for()
    page.locator('nav button').filter(has_text='Library').click()
    assert page.locator('article').count()==1
    page.evaluate("fire('tauri://drag-drop',{paths:['pixel.apk'],position:{x:1,y:2}})")
    page.locator('article').nth(1).wait_for()
    click('Bad Pixel Detector')
    click('Remove download')
    click('Confirm removal of local APK')
    page.locator('article').nth(1).wait_for(state='detached')
    click('Discover')
    page.locator('article').first.locator('.action').click()
    page.locator('article').first.get_by_text('Open',exact=True).wait_for()
    click('Open APK')
    page.get_by_text('Unsupported APK',exact=False).wait_for()
    assert not errors,errors
    print("Simulated desktop events passed")
    page.keyboard.press('Escape')
    page.add_init_script("""(()=>{
      window.calls=[]
      const later=()=>{const t=window.__TAURI_INTERNALS__, orig=t.invoke
      t.invoke=async(cmd,args)=>{
        calls.push([cmd,args])
        if(cmd==='pending')return ['shortcut:android:org.example.demo']
        if(cmd==='android_status')return [true,[{package:'org.example.demo',name:'Demo application'}]]
        if(cmd==='open_android')return 'android:'+args.id
        if(cmd==='desktop'||cmd==='associate')return
        return orig(cmd,args)
      }}
      document.addEventListener('readystatechange',()=>{if(document.readyState==='interactive')later()})
    })()""")
    page.reload()
    page.wait_for_function("() => calls.some(([c,a])=>c==='open_android'&&a.id==='org.example.demo')")
    page.locator('nav button').filter(has_text='Library').click()
    page.get_by_label('Pin Demo application').click()
    assert page.evaluate("calls.some(([c,a])=>c==='desktop'&&a.id==='android:org.example.demo')")
    click('Settings')
    click('Software')
    click('Start Android')
    page.wait_for_function("() => calls.some(([c,a])=>c==='open_android'&&a.software)")
    click('Add KITE')
    click('Register KITE')
    assert page.evaluate("calls.some(([c,a])=>c==='desktop'&&a.id==='')&&calls.some(([c])=>c==='associate')")
    click('Discover')
    click('Expression Evaluator')
    click('Add to desktop')
    assert page.evaluate("calls.some(([c,a])=>c==='desktop'&&a.id==='dudeofx.eval')")
    assert not errors, errors
    print('Android library, GPU preference and shortcut commands passed with simulated IPC')
