import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import {
  assertNoHorizontalOverflow,
  attachPageGuards,
  gotoWithStream,
  openSettingsTab,
  Rig,
  test,
} from './support';

const leadToken = (rig: Rig) => fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();

test('t07_moves_worker_to_second_fake_harness_sets_cross_harness_and_lead_reads_readonly', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);

  try {
    await gotoWithStream(page, rig.url('/settings'));

    // Move the worker role to the second fake harness (`fake-oneshot`).
    await openSettingsTab(page, 'roles');
    const workerRow = page.locator('[data-role-row="worker"]');
    await expect(workerRow).toBeVisible();
    await workerRow.getByRole('button', { name: 'Edit' }).click();

    const roleForm = page.locator('[data-role-form="worker"]');
    await roleForm.getByLabel('Harness').selectOption('fake-oneshot');
    await roleForm.getByRole('button', { name: 'Save role' }).click();
    await expect(roleForm).toHaveCount(0);
    await expect(workerRow).toContainText('fake-oneshot');

    // Set review.cross_harness to `require`.
    await openSettingsTab(page, 'general');
    const crossSelect = page.getByLabel('Cross-harness review');
    await crossSelect.selectOption('require');
    await expect(crossSelect).toHaveValue('require');

    // Check Harnesses and Configuration tabs render cleanly at 1280px and 390px.
    await openSettingsTab(page, 'harnesses');
    await expect(page.locator('[data-harness-sheet="fake-oneshot"]')).toBeVisible();
    await assertNoHorizontalOverflow(page);

    await openSettingsTab(page, 'configuration');
    await expect(page.locator('[data-settings-tab="configuration"]')).toContainText('config.toml');
    await assertNoHorizontalOverflow(page);

    // Create a card and verify its run uses `fake-oneshot`.
    const createRes = await page.request.post(rig.url('/api/cards', false), {
      headers: { Authorization: `Bearer ${rig.token}` },
      data: {
        project: 'repo',
        title: 'Settings harness check',
        status: 'todo',
        assignee: 'worker',
      },
    });
    expect(createRes.ok()).toBeTruthy();
    const created = (await createRes.json()) as { id: number };

    await expect
      .poll(
        async () => {
          const res = await page.request.get(rig.url(`/api/cards/${created.id}/runs`, false), {
            headers: { Authorization: `Bearer ${rig.token}` },
          });
          if (!res.ok()) return null;
          const runs = (await res.json()) as Array<{ harness?: string | null }>;
          return runs[0]?.harness ?? null;
        },
        { timeout: 15_000 },
      )
      .toBe('fake-oneshot');

    // Open settings as the lead: same values, disabled fields, no button that saves.
    const leadPage = await context.newPage();
    const leadGuards = attachPageGuards(leadPage);
    await gotoWithStream(leadPage, `${rig.url('/settings', false)}#token=${leadToken(rig)}`);

    const leadCross = leadPage.getByLabel('Cross-harness review');
    await expect(leadCross).toHaveValue('require');
    await expect(leadCross).toBeDisabled();
    await expect(leadPage.getByRole('button', { name: /Save/ })).toHaveCount(0);

    await openSettingsTab(leadPage, 'roles');
    await expect(leadPage.locator('[data-role-row="worker"]')).toContainText('fake-oneshot');
    await expect(leadPage.getByRole('button', { name: 'New role' })).toHaveCount(0);
    await leadPage.locator('[data-role-row="worker"]').getByRole('button', { name: 'View' }).click();
    const leadRoleForm = leadPage.locator('[data-role-form="worker"]');
    await expect(leadRoleForm.getByLabel('Harness')).toHaveValue('fake-oneshot');
    await expect(leadRoleForm.getByLabel('Harness')).toBeDisabled();
    await expect(leadRoleForm.getByRole('button', { name: 'Save role' })).toHaveCount(0);

    leadGuards.assertClean();
    await leadPage.close();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
