import { expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { hash } from 'node:crypto'
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { basename, resolve } from 'node:path'

// SHA-256 from the independent ISSUE-0014 qualification run, in tab order.
const rendered = [
  [
    '0e6ba3958eaed47b89e72adedf96daa32c22e26485f66fee5b023b3cf5ab2bcd',
    '4fa461b680050fb8ea919a78ab788377eccf8cd6a4a8b902ce3af0149903c024',
    'da11cf58abe075ee8433041055fc775376db3f5e1d8f4257ac47ba8ab28d3c4e',
  ],
  [
    '446ee46f401539b88d746b82e21c09ba1a12cdc8a2fa217425939ff04ba3ea18',
    'e7d34a649a7075a47dbcb2d8a291a24dee6d34fc10b1fa773315f0b203de2480',
    'e94853d067e5e45ae8b273849306e16c852e84f961423da0e663fb4afdf8a711',
  ],
]

export async function irsa(ui, origin) {
  const { page, mobile, activate, button, at, details, dialog, article, open, dismiss, close } = ui
  const bindings = JSON.parse(await readFile('../../docs/issues/ISSUE-0014/irsa.json', 'utf8'))
  const installed = bindings.map((b) =>
    existsSync(resolve('../../.local/qualification-0014', basename(b.uri))),
  )
  const checkOrigin = async (container, pictures) => {
    await expect(container).toContainText('Fink')
    assert.equal((await container.textContent()).includes('IRSA'), pictures)
  }
  const step = async (target, action = button('Next change')) => {
    await activate(action)
    const time = Date.parse('2026-03-' + target + ':00Z')
    await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', String(time))
  }

  await page.goto(origin)
  await at('04:34')
  if (mobile) await details.locator('.summary').tap()
  await step('22T04:35')
  assert.equal(new URLSearchParams(new URL(page.url()).hash.slice(5)).get('set'), 'rust-irsa')
  // Evidence before the first measurement has no detection to pin.
  await open()
  await page.reload()
  await expect(article('44075')).toBeVisible()
  await dismiss()
  await step('22T08:00')
  await expect(details.locator('.missing')).toHaveCount(3)
  await checkOrigin(details.locator('.origin'), false)
  await open()
  await activate(dialog.getByRole('button', { name: 'Open Science' }))
  await expect(dialog.locator('.imageReceipt')).toContainText('Unverified image')
  assert.ok(!/\.tar\.gz|08:05|2026-12|data:image\/png/.test(await dialog.innerHTML()))
  await dismiss()
  await step('22T08:05')
  await expect(details.locator('.thumb img')).toHaveCount(installed[0] ? 3 : 0)
  await step('22T23:10')
  await step('26T08:00')
  await expect(details.locator('.missing')).toHaveCount(3)
  await checkOrigin(details.locator('.origin'), false)
  await step('26T08:05')
  await open()
  await expect(article('44084')).toContainText('Matching detection ' + bindings[0].candid)
  let science
  for (const [i, b] of bindings.entries()) {
    await activate(dialog.locator('button[data-point="' + b.candid + '"]'))
    await checkOrigin(dialog.locator('p').first(), installed[i])
    for (const [j, kind] of ['Template', 'Science', 'Difference'].entries()) {
      await activate(
        dialog.getByRole('button', { name: j === 0 ? 'Open Reference' : kind, exact: true }),
      )
      await expect(dialog.getByRole('link', { name: 'ZTF via IRSA' })).toHaveAttribute('href', b.uri)
      await expect(dialog).toContainText('Detection ' + b.candid)
      if (i === 0 && kind === 'Science') science = page.url()
      const image = dialog.locator('.enlarged img')
      if (!installed[i]) {
        await expect(image).toHaveCount(0)
        await expect(dialog.locator('.imageReceipt')).toContainText('Unverified image')
        await expect(dialog.locator('details')).toHaveCount(0)
        continue
      }
      await expect(image).toBeVisible()
      const dimensions = await image.evaluate(async (el) => {
        await el.decode()
        return [el.naturalWidth, el.naturalHeight]
      })
      assert.deepEqual(dimensions, [63, 63])
      const data = (await image.getAttribute('src')).split(',')[1]
      assert.equal(hash('sha256', Buffer.from(data, 'base64')), rendered[i][j])
      await expect(dialog).toContainText('Historical availability unknown')
      await expect(dialog).toContainText(
        'Simulated delivery ' + (i ? 26 : 22) + ' Mar 2026 · 08:05:00 UTC',
      )
      await expect(dialog).toContainText('20 Dec 2026 · ' + b.utc.slice(11, 19) + ' UTC')
      await expect(dialog).toContainText(String(b.jdstartref) + ' – ' + b.jdendref)
      await expect(dialog).toContainText('Independent stretch')
      await activate(dialog.locator('summary'))
      const packet = dialog.locator('details')
      await expect(packet).toContainText(b.member)
      await expect(packet).toContainText(b.jd)
      await expect(packet).toContainText(b.products['cutout' + kind].pixelsSha256)
      await expect(packet).toContainText(rendered[i][j])
      assert.ok(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth))
    }
    await activate(dialog.getByRole('button', { name: 'View light curve and evidence' }))
  }
  await step('22T23:10', article('44084').getByRole('button', { name: 'View this step' }))
  await open()
  await expect(dialog.locator('code')).toHaveText(bindings[0].candid)
  await expect(dialog.locator('.thumb img')).toHaveCount(installed[0] ? 3 : 0)
  const html = await page.content()
  assert.ok(
    ![bindings[1].candid, basename(bindings[1].uri), bindings[1].pid].some((v) => html.includes(v)),
  )
  await dismiss()
  await step('22T08:05', button('Previous change'))
  await step('22T08:00', button('Previous change'))
  await expect(page.locator('img')).toHaveCount(0)
  await page.getByRole('slider').press('ArrowLeft')
  await at('07:59')
  assert.ok(!/data:image\/png|ZTF26aaonmha|\.avro|\.tar\.gz/.test(await page.content()))

  // Both observations are visible at this cutoff. Only the exact saved
  // detection may reopen, even when either packet is unavailable.
  await page.goto(science)
  await expect(dialog).toContainText('Detection ' + bindings[0].candid)
  await expect(dialog.getByRole('button', { name: 'Science', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
  const params = () => new URLSearchParams(new URL(science).hash.slice(5))
  const reject = async (link) => {
    await page.goto(origin + '/#sky?' + link)
    await expect(page).not.toHaveURL(/[?&](?:event|evidence|image|candid)=/)
    await expect(page.locator('#catalog')).toBeVisible()
    await expect(page.locator('#modal')).toBeEmpty()
    await expect(page.locator('img')).toHaveCount(0)
  }
  for (const [key, value] of [
    ['viewportAt', String(Number(params().get('at')) - 60000)],
    ['position', 'unknown'],
    ['compare', 'unknown'],
    ['instrument', 'unknown'],
    ['sensor', 'unknown'],
    ['miss', '1'],
  ]) {
    const link = params()
    link.set(key, value)
    await reject(link)
  }
  for (const candid of [null, '', 'unknown', bindings[1].candid]) {
    const link = params()
    if (candid === null) link.delete('candid')
    else if (candid === bindings[1].candid) link.append('candid', candid)
    else link.set('candid', candid)
    await reject(link)
    link.delete('image')
    link.set('evidence', '1')
    await reject(link)
  }
  const requests = []
  page.on('request', (request) => {
    if (request.url().startsWith(origin + '/api/view')) requests.push(request.url())
  })
  for (const revision of [null, 'stale']) {
    const link = params()
    if (revision === null) link.delete('revision')
    else link.set('revision', revision)
    await page.goto(origin + '/#sky?' + link)
    await expect(page.locator('#datasetPicker')).toBeVisible()
    assert.deepEqual(requests.splice(0), [origin + '/api/view?at=0'])
  }
  await activate(page.locator('#useDataset'))
  await at('04:34')
  await close()
  console.log(
    'Passed IRSA replay and rewind',
    mobile ? 'mobile' : 'desktop',
    installed.filter(Boolean).length * 3,
    'verified images',
  )
}
