const assert = require('node:assert/strict');
const { mkdtempSync, rmSync, readFileSync, writeFileSync } = require('node:fs');
const { join, resolve } = require('node:path');
const { tmpdir } = require('node:os');
const { pathToFileURL } = require('node:url');
const { execFileSync } = require('node:child_process');
const { Driver, By, Keys, Select, wait } = require('./webdriver.cjs');

const ROOT = resolve(__dirname, '../..');
const BINARY = join(process.env.CARGO_TARGET_DIR || join(ROOT, 'target'), 'debug/planorama');
const len = value => value instanceof Set ? value.size : value.length;
const truth = value => Array.isArray(value) ? value.length > 0 : !!value;

class ViewerTests {
    constructor(driver, temp) { this.driver = driver; this.temp = temp; }
    assertEqual(actual, expected) { assert.deepStrictEqual(actual, expected); }
    assertNotEqual(actual, expected) { assert.notDeepStrictEqual(actual, expected); }
    assertTrue(value, message) { assert.ok(truth(value), message); }
    assertFalse(value) { assert.ok(!truth(value)); }
    assertIn(part, value) { assert.ok(value.includes(part), JSON.stringify({part, value})); }
    assertNotIn(part, value) { assert.ok(!value.includes(part), JSON.stringify({part, value})); }
    assertGreater(a, b) { assert.ok(a > b, a + ' > ' + b); }
    assertLessEqual(a, b) { assert.ok(a <= b, a + ' <= ' + b); }
    assertIsNone(value) { assert.equal(value, null); }
    find(selector) { return this.driver.find_element(By.CSS_SELECTOR, selector); }
    view_box() { return this.driver.execute_script("return document.querySelector('#viewport > svg').getAttribute('viewBox')"); }
    load(...args) {
        const options = typeof args.at(-1) === 'object' ? args.pop() : {};
        const output = join(this.temp, 'viewer.html');
        execFileSync(BINARY, [...args, '--format', 'html', '-o', output], {
            input: options.input_plan ? JSON.stringify(options.input_plan) : undefined,
            encoding: 'utf8', cwd: ROOT, timeout: 120000, maxBuffer: 16 * 1024 * 1024,
        });
        if (options.transform) writeFileSync(output, options.transform(readFileSync(output, 'utf8')));
        this.driver.get(pathToFileURL(output).href);
        wait(() => this.find('#result-count').text.includes('resources'), 'viewer resources');
    }
    check_logs() {
        const errors = this.driver.get_log('browser').filter(entry => entry.level === 'SEVERE');
        const requests = this.driver.get_log('performance').map(entry => JSON.parse(entry.message).message);
        const remote = requests.filter(entry => entry.method === 'Network.requestWillBeSent' && /^https?:/.test(entry.params.request.url)).map(entry => entry.params.request.url);
        assert.deepEqual(errors, []);
        assert.deepEqual(remote, []);
    }
    overview_frame() {
        wait(() => this.driver.execute_script(`
            const b = document.querySelector('#viewport > svg').viewBox.baseVal;
            const r = document.getElementById('overview-frame');
            return ['x','y','width','height'].every(k => Math.abs(Number(r.getAttribute(k)) - b[k]) < .001);
        `), 'overview frame follows viewBox');
    }
    load_overview(...args) {
        const output = join(this.temp, 'overview.html');
        execFileSync(BINARY, [...args, '--view', 'overview', '--format', 'html', '-o', output], {cwd: ROOT});
        this.driver.get(pathToFileURL(output).href);
    }
    test_overview_inspects_members_and_restores_keyboard_focus() {
        this.load_overview('examples/plan.json');
        const cards = this.driver.find_elements(By.CSS_SELECTOR, 'svg [role="button"]');
        const addresses = [];
        for (const card of cards) {
            card.send_keys(Keys.ENTER);
            const rows = this.driver.find_elements(By.CSS_SELECTOR, 'dialog[open] li');
            this.assertEqual(rows.length, Number(card.find_element(By.CSS_SELECTOR, 'text').text));
            addresses.push(...rows.map(row => row.text));
            this.find('dialog button').send_keys(Keys.ESCAPE);
            wait(() => this.driver.execute_script('return document.activeElement === arguments[0]', card), 'return to overview group');
        }
        this.assertEqual(addresses.length, 6);
        this.assertTrue(addresses.some(value => value.includes('aws_s3_bucket.legacy') && value.includes('Delete')));
        this.load_overview('examples/plan.json', '--anonymize');
        this.assertNotIn('aws_s3_bucket.legacy', this.driver.execute_script('return document.documentElement.outerHTML'));
        this.find('svg [role="button"]').click();
        this.find('dialog button').click();
        this.assertFalse(this.driver.execute_script('return document.querySelector("dialog").open'));
    }
    test_overview_keeps_new_members_when_previous_close_is_pending() {
        this.load_overview('examples/plan.json');
        this.driver.execute_script(`
            const groups = document.querySelectorAll('svg [role="button"]');
            const dialog = document.querySelector('dialog');
            groups[0].dispatchEvent(new MouseEvent('click'));
            dialog.addEventListener('close', () => { window.previousClosed = true; }, {once:true});
            dialog.close();
            groups[1].dispatchEvent(new MouseEvent('click'));
        `);
        wait(() => this.driver.execute_script('return window.previousClosed'), 'queued close dispatched');
        this.assertIn('aws_s3_bucket.legacy', this.find('dialog[open] section').text);
    }
    test_overview_reflows_cards_without_shrinking_text() {
        this.load_overview('examples/plan.json');
        const cards = () => this.driver.execute_script("return Array.from(document.querySelectorAll('svg g'), g => g.getBoundingClientRect().toJSON())");
        const wide = cards();
        this.assertEqual(wide[0].top, wide[1].top);
        try {
            this.driver.execute_cdp_cmd('Emulation.setDeviceMetricsOverride', {width:390, height:700, deviceScaleFactor:1, mobile:false});
            wait(() => cards()[1].top > cards()[0].bottom, 'single column');
            const narrow = cards();
            this.assertEqual(narrow.length, wide.length);
            this.assertTrue(narrow.every(card => card.width >= 300 && card.right <= 390));
            this.assertTrue(this.driver.execute_script("return document.documentElement.scrollWidth <= innerWidth"));
        } finally {
            this.driver.execute_cdp_cmd('Emulation.clearDeviceMetricsOverride', {});
        }
        wait(() => cards()[0].top === cards()[1].top, 'wide layout restored');
    }
    test_card_review_highlights_and_themes() {
        this.load('examples/plan.json');
        const control = this.find('#review-actions button[data-action="replace"]');
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '#review-actions [data-action="read"]'));
        control.send_keys(Keys.ENTER);
        const match = this.find('[data-viewer-match]');
        this.assertEqual(match.get_attribute('data-terraform-address'), 'module.app.aws_instance.web[1]');
        this.assertEqual(this.find('[data-viewer-match] [data-resource-name]').text, 'web[1]');
        this.assertIn('module.app.aws_instance.web[1]', this.find('[data-viewer-match] [data-resource-address]').text);
        this.assertEqual(this.driver.execute_script('return getComputedStyle(arguments[0]).outlineStyle', match), 'solid');
        control.send_keys(Keys.ENTER);
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-match]'));
        const theme = this.find('#theme');
        this.assertEqual(theme.get_attribute('value'), 'auto');
        for (const mode of ['dark','light']) {
            this.driver.execute_script("arguments[0].value=arguments[1]; arguments[0].dispatchEvent(new Event('change'))", theme, mode);
            this.assertEqual(this.driver.execute_script("return document.documentElement.dataset.theme"), mode);
            this.assertEqual(this.driver.execute_script("return getComputedStyle(document.querySelector('#viewport > svg')).filter !== 'none'"), mode === 'dark');
        }
        this.find('#review-actions button[data-action="delete"]').click();
        this.find('#clear').click();
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-match]'));
        const address = 'module.app.aws_instance.web["a.b"]';
        this.load('-', {input_plan: {format_version:'1.2',resource_changes:[{address, type:'aws_instance'}]}});
        this.assertEqual(this.find('[data-resource-name]').text, 'web["a.b"]');
    }
    test_review_dashboard_distinguishes_actions_and_unavailable_diagnostics() {
        this.load('examples/plan.json');
        this.find('#review summary').send_keys(Keys.ENTER);
        wait(() => this.find('#review-count').text.includes('6 of 6'), 'review counts');
        this.assertIn('Replace (1)', this.find('#review-actions').text);
        this.assertIn('Unresolved references unavailable', this.find('#review-findings').text);
        this.find('#review-categories button:nth-child(2)').send_keys(Keys.ENTER);
        this.find('#review-targets button').send_keys(Keys.ENTER);
        this.assertEqual('aws_s3_bucket.legacy', this.find('[data-viewer-selected]').get_attribute('data-terraform-address'));
        this.load('examples/plan.json', '--html-semantic-diagnostics', '--changed-only');
        this.find('#review summary').send_keys(Keys.ENTER);
        wait(() => this.find('#review-findings').text.includes('findings omitted'), 'review findings');
        this.assertIn('Unresolved references (', this.find('#review-categories').text);
    }
    test_review_dashboard_counts_drift_on_relationships_and_cards() {
        const plan = JSON.parse(readFileSync(join(ROOT, 'tests/fixtures/association-plan.json')));
        const association = 'aws_route_table_association.private';
        const subnet = 'aws_subnet.private';
        plan.resource_drift = plan.resource_changes
            .filter(r => [association, subnet].includes(r.address))
            .map(({address, type, change}) => ({address, type, change: {actions: ['delete'], before: change.after}}));
        this.load('-', {input_plan: plan});
        this.find('#review summary').send_keys(Keys.ENTER);
        wait(() => this.find('#review-categories').text.includes('Drift'), 'drift category');
        const drift = this.driver.find_elements(By.CSS_SELECTOR, '#review-categories button').find(el => el.text.startsWith('Drift'));
        this.assertEqual(drift.text, 'Drift (2)');
        drift.send_keys(Keys.ENTER);
        const targets = this.driver.find_elements(By.CSS_SELECTOR, '#review-targets button');
        this.assertEqual(targets.map(el => el.text).sort(), [association, subnet].map(address => address + ' · managed').sort());
        targets.find(el => el.text.startsWith(association)).send_keys(Keys.ENTER);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-source-address'), association);
    }
    test_relation_groups_use_verified_deployment_region() {
        this.load('tests/fixtures/vpc-controls-plan.json');
        const scope = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-provider-data').textContent).find(r => r[1] === 'aws_vpc_dhcp_options_association.main')[5]");
        this.assertEqual(scope.region, 'us-east-1');
        this.load('tests/fixtures/association-plan.json');
        this.find('#open-groups').send_keys(Keys.ENTER);
        Select(this.find('#group-by')).select_by_value('scope');
        const region = this.driver.find_elements(By.CSS_SELECTOR, '#group-list summary').find(el => el.text.includes('us-east-1'));
        region.send_keys(Keys.ENTER);
        wait(() => this.find('#group-list').text.includes('aws_route_table_association.private'), 'association scope');
    }
    test_group_explorer_keeps_instances_and_selects_from_keyboard() {
        this.load('examples/plan.json');
        this.find('#open-groups').send_keys(Keys.ENTER);
        for (const mode of ['scope', 'service', 'type', 'module', 'instances']) {
            Select(this.find('#group-by')).select_by_value(mode);
            this.assertIn('6 of 6 resources visible', this.find('#group-count').text);
        }
        const item = this.driver.find_elements(By.CSS_SELECTOR, '#group-list summary').find(el => el.text.includes('aws_instance.web (2)'));
        item.send_keys(Keys.ENTER);
        wait(() => this.driver.find_elements(By.CSS_SELECTOR, '#group-list button').length === 2, 'expanded instance group');
        this.find('#group-list button').send_keys(Keys.ENTER);
        this.assertIn('aws_instance.web[', this.find('[data-viewer-selected]').get_attribute('data-terraform-address'));
    }
    test_vpc_folding_aggregates_and_restores_original_relationships() {
        const plan = JSON.parse(readFileSync(join(ROOT,'tests/fixtures/association-plan.json')));
        const resources = plan.configuration.root_module.resources;
        const changes = plan.resource_changes;
        for (const name of ['left','right']) {
            const address = 'aws_vpc.'+name;
            resources.push({address,provider_config_key:'aws'});
            changes.push({address,type:'aws_vpc',change:{actions:['create'],after:{id:'vpc-'+name}}});
        }
        const refs = address => ({references:[address+'.id']});
        const subnet = structuredClone(changes[0]), association = structuredClone(changes[2]);
        subnet.address = 'aws_subnet.second'; subnet.change.after.id = 'subnet-second';
        association.address = 'aws_route_table_association.second'; association.change.after.subnet_id = 'subnet-second';
        changes.push(subnet,association);
        const other = structuredClone(resources[2]);
        other.address = association.address; other.expressions.subnet_id = refs(subnet.address);
        resources.push({address:subnet.address,provider_config_key:'aws',expressions:{vpc_id:refs('aws_vpc.left')}},other);
        resources[0].expressions = {vpc_id:refs('aws_vpc.left')};
        resources[1].expressions = {vpc_id:refs('aws_vpc.right'), extra:refs(subnet.address)};
        this.load('-', {input_plan:plan});
        const original = this.driver.execute_script("return document.querySelector('#viewport > svg').innerHTML");
        const toggle = () => this.find('#vpc-toggle').send_keys(Keys.ENTER);
        const selectVpc = name => this.driver.execute_script("const s=document.querySelector('#vpc-destination');s.value=[...s.options].find(o=>o.text.endsWith(arguments[0])).value;s.dispatchEvent(new Event('change'))",name);
        const groups = () => this.driver.execute_script("return [...document.querySelectorAll('[data-vpc-aggregate]')].map(g=>[g.dataset.vpcAggregate,g.dataset.directionality,Number(g.dataset.count)])");
        for (let cycle=0;cycle<2;cycle++) {
            selectVpc('left'); toggle();
            this.assertTrue(groups().some(([k,d,n])=>k==='association' && d==='undirected' && n===2));
            this.assertTrue(groups().some(([k,d])=>k==='dependency' && d==='directed'));
            selectVpc('right'); toggle();
            this.assertEqual(groups().filter(([k])=>k==='association'),[['association','undirected',2]]);
            toggle(); selectVpc('left'); toggle();
            this.assertEqual(this.driver.execute_script("return document.querySelector('#viewport > svg').innerHTML"), original);
        }
    }
    test_provider_boundaries_and_modules_restore_the_diagram() {
        this.load('tests/fixtures/mixed-platforms-plan.json');
        const state = () => this.driver.execute_script("return document.querySelector('#viewport > svg').innerHTML");
        const before = state();
        this.assertTrue(before.includes('Cross-provider ref'));
        this.find('#vpc-toggle').click();
        this.assertTrue(state().includes('data-vpc-hidden'));
        this.assertTrue(state().includes('data-vpc-aggregate'));
        this.find('#expand-groups').click();
        this.assertEqual(state(),before);
        const plan = JSON.parse(readFileSync(join(ROOT,'tests/fixtures/docker-network-plan.json'),'utf8'));
        const root = plan.configuration.root_module;
        plan.configuration.root_module = {module_calls:{app:{module:root}}};
        for (const row of plan.resource_changes) {
            row.address='module.app.'+row.address;
            row.module_address='module.app';
        }
        this.load('-', {input_plan:plan});
        const original = state();
        this.assertTrue(this.find('#vpc-destination').text.includes('module.app'));
        this.find('#vpc-toggle').click();
        this.assertTrue(state().includes('module.app · 4'));
        this.find('#expand-groups').click();
        this.assertEqual(state(),original);
    }
    test_save_revealed_section_on_wide_screen() {
        this.load('examples/plan.json');
        const width=Number(this.view_box().split(' ')[2]);
        this.driver.execute_script("document.querySelector('#viewport').style.cssText='width:1200px;height:32px;min-height:0'");
        this.find('#section-go').click();
        const box=this.view_box();
        this.assertGreater(Number(box.split(' ')[2]),4*width);
        this.find('#view-save').click();
        wait(()=>this.find('#view-status').text.includes('View saved'),'save wide section');
        this.find('#fit').click();
        this.find('#view-restore').click();
        wait(()=>this.view_box()===box,'restore wide section');
        this.find('#view-reset').click();
    }
    test_saved_view_is_scoped_and_resettable() {
        const plan=JSON.parse(readFileSync(join(ROOT,'tests/fixtures/logical-actions-plan.json'),'utf8'));
        plan.resource_changes=plan.resource_changes.slice(0,3);
        for (const row of plan.resource_changes) {
            row.address='module.private.'+row.address;
            row.module_address='module.private';
        }
        const load=()=>this.load('-',{input_plan:plan});
        load();
        const original=this.view_box();
        const click=id=>this.find('#'+id).click();
        this.find('#logical-filters summary').click();
        this.find('#logical-filters input[data-action="create"]').click();
        click('vpc-toggle');
        this.driver.execute_script("document.querySelector('#search-action').selectedIndex=1; document.querySelector('#search').value='secret'");
        click('zoom-in');
        const box=this.view_box();
        click('view-save');
        wait(()=>this.find('#view-status').text.includes('View saved'),'save view');
        this.assertFalse(this.driver.execute_script('return /private|secret/.test(JSON.stringify(localStorage))'));
        this.load('examples/plan.json');
        click('view-restore');
        wait(()=>this.find('#view-status').text.includes('No saved view'),'different diagram');
        load();
        click('view-restore');
        wait(()=>this.view_box()===box,'restore viewport');
        this.assertTrue(this.driver.execute_script("return !!document.querySelector('[data-vpc-overlay]') && !!document.querySelector('[data-html-filtered]') && document.querySelector('#search-action').selectedIndex===1"));
        this.driver.execute_script("localStorage.setItem(Object.keys(localStorage).find(k=>k.startsWith('planorama.view.')), '{}')");
        click('view-restore');
        wait(()=>this.find('#view-status').text.includes('invalid'),'invalid storage');
        this.assertEqual(this.view_box(),box);
        click('view-reset');
        wait(()=>this.view_box()===original,'reset');
        this.assertFalse(this.driver.execute_script("return !!document.querySelector('[data-vpc-overlay],[data-html-filtered]')"));
    }
    test_medium_card_grid_in_both_formats() {
        const plan={format_version:'1.2',resource_changes:Array.from({length:10},(_,i)=>({
            address:'aws_s3_bucket.n'+i,type:'aws_s3_bucket',name:'n'+i,mode:'managed',change:{actions:['create'],after:{}}
        }))};
        this.load('-',{input_plan:plan});
        const xs=this.driver.execute_script("return [...document.querySelectorAll('#viewport [data-terraform-address] > rect:first-of-type')].map(el=>el.getAttribute('x'))");
        const svg=execFileSync(BINARY,['-','-o','-'],{input:JSON.stringify(plan),encoding:'utf8'});
        this.assertEqual(xs,[...svg.matchAll(/data-terraform-address=[^\n]*\n<rect x="(\d+)"/g)].map(m=>m[1]));
        this.assertEqual(new Set(xs).size,2);
    }
    test_folded_module_tracks_visible_actions() {
        const plan = JSON.parse(readFileSync(join(ROOT, 'tests/fixtures/logical-actions-plan.json'), 'utf8'));
        plan.resource_changes = plan.resource_changes.slice(0,3);
        for (const row of plan.resource_changes) {
            row.address = 'module.app.' + row.address;
            row.module_address = 'module.app';
        }
        this.load('-', {input_plan:plan});
        this.find('#logical-filters summary').click();
        const visible = () => this.driver.execute_script(`
            return [...document.querySelectorAll('[data-vpc-overlay]')]
              .filter(el => !el.closest('[data-html-filtered]')).map(el => el.textContent).join('');
        `);
        const filter = action => this.find('#logical-filters input[data-action="'+action+'"]').click();
        this.find('#vpc-toggle').click();
        this.assertIn('module.app · 3',visible());
        filter('create');
        this.assertIn('module.app · 1',visible());
        filter('update');
        this.assertEqual(visible(),'');
        filter('update');
        this.assertIn('module.app · 1',visible());
        this.find('#expand-groups').click();
        this.assertEqual(visible(),'');
    }
    test_folded_vpc_respects_filtered_connector_endpoints() {
        this.load('tests/fixtures/apprunner-plan.json');
        this.find('#logical-filters summary').click();
        const filter = this.find('#logical-filter-controls fieldset[data-resource-type="aws_apprunner_vpc_connector"] input[data-action="create"]');
        const toggle = this.find('#vpc-toggle');
        const links = () => this.driver.execute_script("return [...document.querySelectorAll('[data-vpc-aggregate=dependency]')].filter(g=>g.querySelector('title').textContent.includes('aws_apprunner_service.')).map(g=>Number(g.dataset.count))");
        filter.click();
        toggle.click();
        this.assertEqual(links(), []);
        filter.click();
        this.assertEqual(links().sort(), [1,1]);
        filter.click();
        this.assertEqual(links(), []);
    }
    test_inline_svg_id_prefix() {
        const args = ['tests/fixtures/association-plan.json','-o','-'];
        const render = prefix => execFileSync(BINARY, [...args,'--svg-id-prefix',prefix], {cwd:ROOT,encoding:'utf8'});
        const page = join(this.temp,'inline.html');
        writeFileSync(page, render('before-') + render('after-'));
        this.driver.get(pathToFileURL(page).href);
        const valid = () => this.driver.execute_script(`
          const ids=[...document.querySelectorAll('[id]')].map(e=>e.id);
          return new Set(ids).size===ids.length && [...document.querySelectorAll('svg')].every(svg =>
            [...svg.querySelectorAll('*'),svg].every(el=>[...el.attributes].every(attr=>{
              const refs = attr.name === 'href' ? [attr.value.slice(1)] :
                ['aria-labelledby','aria-describedby'].includes(attr.name) ? attr.value.split(' ') :
                [...attr.value.matchAll(/url\\(#([^)]*)\\)/g)].map(m=>m[1]);
              return refs.every(id=>svg.contains(document.getElementById(id)));
            })));
        `);
        this.assertTrue(valid());
        this.driver.execute_script("document.querySelector('svg').remove()");
        this.assertTrue(valid());
        assert.throws(() => render('bad prefix'), /svg-id-prefix/);
    }
    test_standalone_svg_names_and_keyboard_focus() {
        const output = join(this.temp, 'accessible.svg');
        execFileSync(BINARY, ['tests/fixtures/association-plan.json', '-o', output], {cwd: ROOT});
        this.driver.get(pathToFileURL(output).href);
        this.assertEqual(this.find('svg').accessible_name, 'Terraform plan');
        const card = this.find('g[data-terraform-address][tabindex]');
        this.assertIn(card.get_attribute('data-terraform-address').split('.').pop(), card.accessible_name);
        const path = this.find('path[data-edge-kind][tabindex]');
        this.assertTrue(path.accessible_name);
        this.driver.execute_script('arguments[0].focus()', path);
        this.assertTrue(this.driver.execute_script('return document.activeElement === arguments[0]', path));
        path.send_keys('\uE004');
        this.assertFalse(this.driver.execute_script('return document.activeElement === arguments[0]', path));
    }
    test_zoom_label_density() {
        this.load(...['one', 'two', 'three', 'four', 'five'].flatMap(state => ['--state', state + '=tests/fixtures/logical-actions-plan.json']), '--state', 'app=examples/plan.json');
        const density = () => this.find('#viewport').get_attribute('data-label-density');
        this.assertEqual(density(), 'overview');
        const address = '[data-terraform-address]:not([data-presentation-header]) text:not([data-resource-type-heading])';
        const opacity = () => this.driver.execute_script('return getComputedStyle(document.querySelector(arguments[0])).opacity', address);
        this.assertEqual(opacity(), '0');
        for (const level of ['intermediate', 'full']) {
            for (let i = 0; i < 20 && density() !== level; i++) this.find('#zoom-in').click();
            this.assertEqual(density(), level);
            this.assertEqual(opacity(), '1');
            const addressOpacity = this.driver.execute_script("return [...document.querySelectorAll('[data-resource-name] ~ [data-resource-address]')].map(el => getComputedStyle(el).opacity)");
            this.assertTrue(addressOpacity);
            this.assertTrue(addressOpacity.every(v => v === (level === 'full' ? '1' : '0')));
        }
        this.load('tests/fixtures/association-plan.json');
        this.assertIsNone(density());
    }
    test_verified_path_between_selections() {
        const names = ['a', 'b', 'long_target_'.repeat(24), 'branch'].map(name => 'terraform_data.' + name);
        this.load('-', {input_plan: {format_version: '1.2',
          resource_changes: names.map(address => ({address, type:'terraform_data'})),
          configuration: {root_module: {resources: names.map((address, i) => ({address,
            expressions: i ? {input: {references: [names[i === 3 ? 0 : i - 1] + '.output']}} : {}}))}}}});
        this.choose(names[0]);
        this.find('#path-start').send_keys(Keys.ENTER);
        this.choose(names[2]);
        this.find('#path-find').send_keys(Keys.ENTER);
        this.assertEqual(this.driver.execute_script("return document.querySelectorAll('#path-steps li').length"), 2);
        this.assertIn('dependency', this.find('#path-steps').text);
        const selected = this.find('[data-viewer-selected]').get_attribute('id');
        this.driver.execute_script("URL.createObjectURL = blob => { blob.text().then(text => window.tracedSvg = text); return 'blob:path'; }; HTMLAnchorElement.prototype.click = function () {}");
        this.find('#export-path').click();
        this.assertIn('download requested', this.find('#export-status').text);
        wait(() => this.driver.execute_script('return !!window.tracedSvg'), 'path export');
        const trace = this.driver.execute_script("const doc = new DOMParser().parseFromString(window.tracedSvg, 'image/svg+xml'); return JSON.parse(doc.querySelector('metadata').textContent)");
        this.assertEqual(trace.scope, 'relationship-path');
        this.assertEqual(trace.relationships.length, 2);
        this.assertEqual(this.driver.execute_script("const doc=new DOMParser().parseFromString(window.tracedSvg,'image/svg+xml'); return [...doc.querySelectorAll('tspan')].filter(t=>/^\\d+\\. /.test(t.textContent) && t.textContent.includes('dependency')).length"),2);
        this.assertTrue(this.driver.execute_script(`
            const frame = document.createElement('iframe'); document.body.append(frame);
            try {
                frame.contentDocument.body.innerHTML = window.tracedSvg;
                const svg = frame.contentDocument.querySelector('svg'), box = svg.viewBox.baseVal;
                const heading = svg.querySelector(':scope > text:last-of-type').getBBox();
                return heading.x >= box.x && heading.y >= box.y &&
                    heading.x + heading.width <= box.x + box.width && heading.y + heading.height <= box.y + box.height;
            } finally { frame.remove(); }
        `));
        this.assertNotIn(names[3], this.driver.execute_script('return window.tracedSvg'));
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
        this.find('#path-clear').click();
        this.assertFalse(this.find('#export-path').is_enabled());
        this.assertEqual(this.driver.execute_script("return document.querySelectorAll('[data-path-step]').length"), 0);
        this.find('#path-start').click();
        this.choose(names[0]);
        this.find('#path-find').click();
        this.assertIn('No verified path', this.find('#path-status').text);
    }
    test_overview_navigation_history_and_exports() {
        this.load('--state', 'one=tests/fixtures/viewer-plan.json', '--state', 'two=tests/fixtures/viewer-plan.json', '--html-diagnostics');
        this.overview_frame();
        const original = this.view_box();
        this.assertTrue(this.driver.execute_script(`
            const root = document.querySelector('#viewport > svg');
            const sources = [...root.querySelectorAll('[data-deployment-scope] > rect, [data-terraform-address] > rect:first-of-type, [data-annotation-card] > rect:first-of-type')];
            const shapes = [...document.querySelectorAll('#overview-shapes rect')];
            return sources.length === shapes.length && sources.every((el,i) => {
                const b = el.getBBox(), m = root.getScreenCTM().inverse().multiply(el.getScreenCTM());
                const p = new DOMPoint(b.x,b.y).matrixTransform(m), s = shapes[i];
                return Math.abs(p.x - s.x.baseVal.value) < .01 && Math.abs(p.y - s.y.baseVal.value) < .01;
            });
        `));
        this.choose('two:aws_ecs_service.app'); this.overview_frame();
        const selected = this.find('[data-viewer-selected]').get_attribute('id');
        this.find('#zoom-in').click(); this.overview_frame();
        const saved = this.view_box();
        this.choose('one:aws_ecs_service.app'); this.overview_frame();
        this.find('#selection-back').click(); this.overview_frame();
        this.assertEqual(this.view_box(), saved);
        this.find('#selection-forward').click(); this.overview_frame();
        this.find('#selection-back').click();
        this.driver.execute_script(`window.diagramBeforeMap = document.querySelector('#viewport > svg').innerHTML;
            window.overviewNodes = [...document.querySelectorAll('#overview-shapes rect')];`);
        const map = this.find('#overview-map');
        map.send_keys(Keys.ARROW_RIGHT, '+'); this.overview_frame();
        this.driver.drag(map, 15, 20); this.overview_frame();
        this.driver.drag(this.find('#viewport'), 35, 20); this.overview_frame();
        this.driver.execute_script("document.getElementById('viewport').dispatchEvent(new WheelEvent('wheel',{deltaY:25,bubbles:true,cancelable:true}))"); this.overview_frame();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
        this.assertTrue(this.driver.execute_script(`return window.diagramBeforeMap === document.querySelector('#viewport > svg').innerHTML && window.overviewNodes.every((el,i)=>el===document.querySelectorAll('#overview-shapes rect')[i]);`));
        map.send_keys(Keys.ARROW_LEFT);
        this.assertEqual(this.driver.execute_script('return document.activeElement.id'), 'overview-map');
        this.driver.execute_script("document.querySelector('main').style.width='750px'; document.querySelector('main').style.height='450px'");
        this.overview_frame();
        map.send_keys('f'); this.overview_frame(); this.assertEqual(this.view_box(), original);
        map.send_keys(Keys.ESCAPE);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
        this.assertFalse(this.driver.execute_script("return document.getElementById('overview').open"));
        this.assertEqual(this.driver.execute_script('return document.activeElement.parentElement.id'), 'overview');
        this.find('#zoom-in').click();
        this.find('#overview summary').send_keys(Keys.ENTER); this.overview_frame();
        for (const kind of ['viewport', 'neighborhood']) {
            this.driver.execute_script(`window.exportText=null; URL.createObjectURL = blob => {window.exportBlob=blob; return 'blob:test';}; HTMLAnchorElement.prototype.click=function(){};`);
            this.find('#export-' + kind).click();
            this.driver.execute_script('window.exportBlob.text().then(text=>window.exportText=text)');
            wait(()=>this.driver.execute_script('return !!window.exportText'), 'overview-free export');
            this.assertFalse(this.driver.execute_script("return /overview-(map|shapes|frame)|Overview map/.test(window.exportText)"));
        }
    }
    test_overview_extreme_bounds_pointer_resize_and_small_screen() {
        for (const box of [[-1000,-500,20000,100], [-300,-900,100,20000]]) {
            this.load('tests/fixtures/viewer-plan.json', {transform: html => html.replace(/(<svg[^>]*viewBox=")[^"]+/, '$1' + box.join(' '))});
            this.overview_frame();
            this.find('#zoom-in').click();
            const before = this.view_box().split(' ').map(Number);
            const target = this.driver.execute_script(`
                const map=document.getElementById('overview-map'), b=map.viewBox.baseVal;
                const x=b.x+b.width*.7,y=b.y+b.height*.4;
                const p=new DOMPoint(x,y).matrixTransform(map.getScreenCTM());
                return {x,y,clientX:p.x,clientY:p.y};
            `);
            this.driver.command('POST', '/actions', {actions:[{type:'pointer',id:'map',parameters:{pointerType:'mouse'},actions:[
                {type:'pointerMove',origin:'viewport',x:Math.round(target.clientX),y:Math.round(target.clientY)},
                {type:'pointerDown',button:0},{type:'pointerUp',button:0}]}]});
            this.driver.command('DELETE','/actions');
            this.overview_frame();
            const after = this.view_box().split(' ').map(Number);
            this.assertEqual(after.slice(2), before.slice(2));
            const tolerance = Math.max(box[2]/250, box[3]/140);
            this.assertTrue(Math.abs(after[0]+after[2]/2-target.x)<tolerance);
            this.assertTrue(Math.abs(after[1]+after[3]/2-target.y)<tolerance);
            this.driver.command('POST', '/actions', {actions:[{type:'pointer',id:'cancel-map',parameters:{pointerType:'mouse'},actions:[
                {type:'pointerMove',origin:this.find('#overview-map'),x:0,y:0},{type:'pointerDown',button:0}]}]});
            this.driver.execute_script("document.getElementById('overview-map').dispatchEvent(new PointerEvent('pointercancel'))");
            const cancelled = this.view_box();
            this.driver.command('POST', '/actions', {actions:[{type:'pointer',id:'cancel-map',parameters:{pointerType:'mouse'},actions:[
                {type:'pointerMove',origin:'pointer',x:10,y:10},{type:'pointerUp',button:0}]}]});
            this.driver.command('DELETE','/actions');
            this.assertEqual(this.view_box(), cancelled);
            this.find('#fit').click(); this.overview_frame();
            this.assertEqual(this.view_box().split(' ').map(Number), box);
        }
        this.driver.execute_cdp_cmd('Emulation.setDeviceMetricsOverride',{width:390,height:700,deviceScaleFactor:1,mobile:false});
        try {
            this.load('tests/fixtures/viewer-plan.json');
            this.assertFalse(this.driver.execute_script("return document.getElementById('overview').open"));
            this.find('#overview summary').send_keys(Keys.ENTER); this.overview_frame();
            this.assertTrue(this.driver.execute_script(`const a=document.querySelector('aside').getBoundingClientRect(),v=document.getElementById('viewport').getBoundingClientRect();return a.bottom<=v.top+1 && v.width>0 && v.height>0;`));
        } finally { this.driver.execute_cdp_cmd('Emulation.clearDeviceMetricsOverride',{}); }
    }
    test_overview_effective_view_and_bounded_rendering() {
        this.load('tests/fixtures/logical-actions-plan.json');
        this.overview_frame();
        const original = this.driver.execute_script("return document.getElementById('overview-shapes').innerHTML");
        this.driver.execute_script("for(const el of document.querySelectorAll('#logical-filter-controls input:checked:not(:disabled)')) el.click()");
        this.overview_frame();
        this.assertNotEqual(this.driver.execute_script("return document.getElementById('overview-shapes').innerHTML"), original);
        this.driver.execute_script("document.getElementById('logical-filter-reset').click()"); this.overview_frame();
        this.assertEqual(this.driver.execute_script("return document.getElementById('overview-shapes').innerHTML"), original);
        this.load('tests/fixtures/viewer-plan.json', '--focus', 'aws_ecs_service.app', '--focus-depth', '0');
        this.overview_frame();
        this.assertFalse(this.driver.execute_script("return !!document.querySelector('#overview-map [data-terraform-address], #overview-map use, #overview-map text, #overview-map path')"));
        this.load('tests/fixtures/viewer-plan.json', {transform: html => html.replace('<script>','<script>const source=document.querySelector(\'#viewport [data-terraform-address] > rect\').parentElement; for(let i=0;i<600;i++){const el=source.cloneNode(true); for(const node of [el,...el.querySelectorAll(\'[id]\')])node.removeAttribute(\'id\'); source.parentElement.append(el);}</script><script>')});
        this.overview_frame();
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '#overview-shapes rect').length, 256);
        this.assertIn('some omitted', this.find('#overview-status').text);
        this.driver.execute_script(`window.shapesBeforePan=document.getElementById('overview-shapes').firstElementChild;for(let i=0;i<100;i++)document.getElementById('zoom-in').click();`);
        this.overview_frame();
        this.assertTrue(this.driver.execute_script("return window.shapesBeforePan===document.getElementById('overview-shapes').firstElementChild"));
    }
    test_logical_action_filters_keyboard_reflow_restore_and_cli_selection() {
        const plan = JSON.parse(readFileSync(join(ROOT, 'tests/fixtures/logical-actions-plan.json'), 'utf8'));
        const updated = plan.resource_changes.find(resource => resource.address === 'aws_iam_policy.update');
        updated.address = 'module.' + 'long_module_'.repeat(18) + '.aws_iam_policy.update';
        updated.previous_address = 'module.' + 'previous_module_'.repeat(18) + '.aws_iam_policy.old';
        this.load('-', '--html-diagnostics', { input_plan: plan });
        this.find('#logical-filters summary').click();
        const before = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            return { height: svg.getAttribute('height'), cards: [...svg.querySelectorAll('[data-annotation-card]')].map(el => [el.getAttribute('transform'), el.firstElementChild.getAttribute('height')]),
                ids: [...svg.querySelectorAll('[data-terraform-address][id]')].map(el => el.id) };
        `);
        this.choose('aws_iam_policy.create_a');
        const checkbox = this.find('#logical-filter-controls fieldset[data-resource-type="aws_iam_policy"] input[data-action="create"]');
        checkbox.send_keys(Keys.SPACE);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]').length, 0);
        this.assertIn('2 hidden by HTML action filters', this.find('#result-count').text);
        this.assertTrue(this.driver.execute_script("return document.getElementById('hotspot-toggle').disabled"));
        this.assertTrue(this.driver.execute_script("return +document.querySelector('#viewport > svg').getAttribute('height') < arguments[0]", Number(before.height)));
        this.assertTrue(this.driver.execute_script(`
            return [...document.querySelectorAll('[data-action-section]:not([data-html-filtered])')].every(section => {
                const border = section.firstElementChild.getBoundingClientRect();
                return [...section.querySelectorAll('[data-placement="logical"]')].every(row => {
                    const bounds = row.getBoundingClientRect();
                    return bounds.top >= border.top && bounds.bottom <= border.bottom + 0.1;
                });
            });
        `));
        this.driver.execute_script(`
            for (const input of document.querySelectorAll('#logical-filter-controls input:checked:not(:disabled)')) input.click();
        `);
        this.assertIn('0 of 10 generated resources visible', this.find('#logical-filter-status').text);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '#results button').length, 0);
        this.assertTrue(this.driver.execute_script(`
            return [...document.querySelectorAll('[data-annotation-section]')].every(section => {
                const frame = section.firstElementChild.getBBox();
                return [...section.querySelectorAll(':scope > [data-annotation-card]')].every(card => {
                    const rect = card.firstElementChild.getBBox(), m = card.transform.baseVal.consolidate().matrix;
                    return m.f + rect.height <= frame.height;
                });
            });
        `));
        for (let i = 0; i < 3; i++) {
            this.find('#logical-filter-reset').click();
            this.driver.execute_script("document.querySelector('#logical-filter-controls input[data-action=create]').click()");
        }
        this.find('#logical-filter-reset').click();
        const after = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            return { height: svg.getAttribute('height'), cards: [...svg.querySelectorAll('[data-annotation-card]')].map(el => [el.getAttribute('transform'), el.firstElementChild.getAttribute('height')]),
                ids: [...svg.querySelectorAll('[data-terraform-address][id]')].map(el => el.id) };
        `);
        this.assertEqual(after, before);
        this.assertEqual(new Set(after.ids).size, after.ids.length);
        this.assertFalse(this.driver.execute_script("return document.getElementById('hotspot-toggle').disabled"));
        this.load('tests/fixtures/logical-actions-plan.json', '--changed-only');
        this.find('#logical-filters summary').click();
        this.find('#logical-filter-reset').click();
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-terraform-address="aws_iam_policy.unchanged"]').length, 0);
    }
    test_logical_action_filters_references_and_multistate_routes() {
        this.load('--state', 'one=tests/fixtures/viewer-plan.json', '--state', 'two=tests/fixtures/viewer-plan.json');
        const result = this.driver.execute_script(`
            const link = [...document.querySelectorAll('a[data-reference-attribute]')].find(a => document.getElementById(a.getAttribute('href').slice(1))?.closest('[data-logical-group]'));
            const target = document.getElementById(link.getAttribute('href').slice(1));
            const group = target.closest('[data-logical-group]');
            const groups = [...document.querySelectorAll('[data-logical-group]')];
            const fieldset = document.querySelectorAll('#logical-filter-controls fieldset')[groups.indexOf(group)];
            const action = target.closest('[data-action-section]').dataset.actionSection;
            fieldset.querySelector('input[data-action="' + action + '"]').click();
            return { target: target.id, owner: link.closest('[data-viewer-target]').id, href: link.getAttribute('href'), text: link.textContent };
        `);
        this.assertIsNone(result.href);
        this.assertIn('hidden by HTML action filters', result.text);
        this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", result.owner);
        this.assertIn('hidden by HTML action filters', this.find('#selection').text);
        this.assertFalse(this.driver.execute_script("return [...document.querySelectorAll('#results button')].some(b => b.dataset.target === arguments[0])", result.target));
        this.find('#logical-filters summary').click();
        this.find('#logical-filter-reset').click();
        this.assertTrue(this.driver.execute_script("return [...document.querySelectorAll('a[href]')].some(a=>a.getAttribute('href') === '#' + arguments[0])", result.target));
        this.load('--state', 'logical=tests/fixtures/logical-actions-plan.json', '--state', 'producer=tests/fixtures/multi/producer.json', '--state', 'consumer=tests/fixtures/multi/consumer.json', '--remote-state', 'consumer:data.terraform_remote_state.network=producer');
        const routes = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const paths = [...svg.querySelectorAll('path[data-cross-state]')];
            const before = paths.map(p => p.getAttribute('d'));
            const points = () => paths.map(p => {
                const coords = p.getAttribute('d').match(/-?\\d+(?:\\.\\d+)?/g).map(Number);
                return [p.dataset.source, p.dataset.target].map((id, i) => {
                    const el = document.getElementById(id), b = el.getBBox();
                    const matrix = svg.getScreenCTM().inverse().multiply(el.getScreenCTM());
                    const origin = new DOMPoint(b.x, b.y).matrixTransform(matrix);
                    return coords[i ? coords.length - 1 : 1] - origin.y;
                });
            });
            const initial = points();
            for (const input of document.querySelectorAll('#logical-filter-controls input:checked:not(:disabled)')) input.click();
            const filtered = points();
            document.getElementById('logical-filter-reset').click();
            return { count: paths.length, initial, filtered, before, restored: paths.map(p=>p.getAttribute('d')) };
        `);
        this.assertGreater(routes.count, 0);
        for (const [index, offsets] of routes.initial.entries()) {
            for (const [end, offset] of offsets.entries()) {
                this.assertLessEqual(Math.abs(offset - routes.filtered[index][end]), 1e-9);
            }
        }
        this.assertEqual(routes.before, routes.restored);
    }
    test_logical_action_filters_large_sample_preserves_routes_and_card_bounds() {
        this.driver.get(pathToFileURL(join(ROOT, 'examples/multi-account/diagram.html')).href);
        wait(() => this.driver.find_elements(By.CSS_SELECTOR, '#logical-filter-controls fieldset').length > 0, 'logical action controls');
        const result = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const paths = [...svg.querySelectorAll('path[data-cross-state]')];
            const original = paths.map(path => path.getAttribute('d'));
            const endpointOffsets = () => paths.map(path => {
                const points = path.getAttribute('d').match(/-?\\d+(?:\\.\\d+)?/g).map(Number);
                return [path.dataset.source, path.dataset.target].map((id, i) => {
                    const target = document.getElementById(id);
                    const m = svg.getScreenCTM().inverse().multiply(target.getScreenCTM());
                    return points[i ? points.length - 1 : 1] - new DOMPoint(0, 0).matrixTransform(m).y;
                });
            });
            const before = endpointOffsets();
            for (const checkbox of document.querySelectorAll('#logical-filter-controls input:not(:disabled)')) checkbox.click();
            const after = endpointOffsets();
            const withinFrames = [...svg.querySelectorAll('[data-annotation-section]')].every(section => {
                const frame = section.firstElementChild.getBoundingClientRect();
                const cards = [...section.querySelectorAll(':scope > [data-annotation-card]')].map(card => card.firstElementChild.getBoundingClientRect());
                return cards.every((card, i) => card.top >= frame.top && card.bottom <= frame.bottom + 0.1 &&
                    cards.slice(i + 1).every(next => card.right <= next.left || next.right <= card.left || card.bottom <= next.top || next.bottom <= card.top));
            });
            const dangling = [...svg.querySelectorAll('a[href]')].some(link => document.getElementById(link.getAttribute('href').slice(1))?.closest('[data-html-filtered]'));
            document.getElementById('logical-filter-reset').click();
            return { before, after, withinFrames, dangling, original, restored: paths.map(path=>path.getAttribute('d')) };
        `);
        this.assertGreater(result.before.length, 0);
        for (let i = 0; i < result.before.length; i++) for (let j = 0; j < 2; j++) this.assertLessEqual(Math.abs(result.before[i][j] - result.after[i][j]), 0.001);
        this.assertTrue(result.withinFrames);
        this.assertFalse(result.dangling);
        this.assertEqual(result.original, result.restored);
    }
    test_api_gateway_references_keep_state_identity_and_hide_payloads() {
        for (const family of ['rest', 'v2']) {
            const fixture = `tests/fixtures/api-gateway-${family}-plan.json`;
            const type = family === 'rest' ? 'aws_api_gateway_integration' : 'aws_apigatewayv2_integration';
            const attribute = family === 'rest' ? 'uri' : 'integration_uri';
            this.load('--state', `one=${fixture}`, '--state', `two=${fixture}`);
            const id = this.choose(`two:${type}.lambda`);
            const reference = this.find(`[id="${id}"] a[data-reference-attribute="${attribute}"]`);
            const target = reference.get_attribute('href').slice(1);
            this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", reference);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
            this.assertIn('two', this.find('#selection').text);
            this.assertIn('aws_lambda_function.app', this.find('#selection').text);
            this.assertFalse(this.driver.execute_script("return document.documentElement.outerHTML.includes('NOT_FOR_OUTPUT')"));
            this.load(fixture, '--focus', `${type}.lambda`, '--focus-depth', '0');
            this.assertEqual(this.driver.execute_script("return [...document.querySelectorAll('#viewport a[href]')].filter(a=>!document.getElementById(a.getAttribute('href').slice(1))).length"), 0);
        }
    }
    test_lambda_references_keep_state_identity_and_hide_payloads() {
        this.load('--state', 'one=tests/fixtures/lambda-plan.json', '--state', 'two=tests/fixtures/lambda-plan.json');
        const id = this.choose('two:aws_lambda_function_url.live');
        const alias = this.find(`[id="${id}"] a[data-reference-attribute="qualifier"]`);
        const target = alias.get_attribute('href').slice(1);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", alias);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
        this.assertIn('two', this.find('#selection').text);
        this.assertIn('aws_lambda_alias.live', this.find('#selection').text);
        this.choose('one:aws_lambda_function.app');
        this.assertEqual(this.driver.execute_script("return JSON.parse(document.getElementById('viewer-data').textContent).length"), 16);
        this.assertFalse(this.driver.execute_script("return document.documentElement.outerHTML.includes('NOT_FOR_OUTPUT')"));
        this.load('tests/fixtures/lambda-plan.json', '--focus', 'aws_lambda_function.app', '--focus-depth', '0');
        this.assertEqual(this.driver.execute_script("return [...document.querySelectorAll('#viewport a[href]')].filter(a=>!document.getElementById(a.getAttribute('href').slice(1))).length"), 0);
    }
    test_changed_context_generation_depth() {
        for (const [args, expected] of [[[], '0 (matches default)'], [['--context-depth', '2'], '2']]) {
            this.load('examples/plan.json', '--changed-only', ...args);
            this.find('#generation-info summary').click();
            this.assertEqual(this.find('#generation-details dt').text, 'Change context depth');
            this.assertEqual(this.find('#generation-details dd').text, expected);
        }
    }
    test_generation_information_full_selected_and_unavailable() {
        this.load('tests/fixtures/viewer-plan.json');
        this.find('#generation-info summary').click();
        this.assertIn('Full input view', this.find('#generation-details').text);
        this.assertIn('omitted (matches default)', this.find('#generation-details').text);
        const revision = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-generation').textContent).generator.revision");
        this.assertIn(`Revision: ${revision || 'unavailable'}`, this.find('#generation-details').text);
        this.load('tests/fixtures/viewer-plan.json', '--changed-only', '--omit-relationship-legend');
        this.find('#generation-info summary').click();
        this.assertIn('Selected view', this.find('#generation-details').text);
        this.assertIn('omitted', this.find('#generation-details').text);
        this.load('tests/fixtures/viewer-plan.json', {transform: text => text.replace(/(<script id="viewer-generation" type="application\/json">)[\s\S]*?(<\/script>)/, '$1null$2')});
        this.find('#generation-info summary').click();
        this.assertIn('Generation metadata unavailable', this.find('#generation-details').text);
    }
    test_changed_paths_are_keyboard_accessible_and_value_free() {
        this.load('tests/fixtures/changed-paths-plan.json');
        this.choose('test.unavailable');
        const summary = this.find('#selection details summary');
        summary.send_keys(Keys.SPACE);
        this.assertIn('Change information unavailable', this.find('#selection').text);
        this.choose('data.test.item');
        this.find('#selection details summary').send_keys(Keys.SPACE);
        this.assertIn('$["data_only"]', this.find('#selection').text);
        this.assertIn('Unknown after values', this.find('#selection').text);
        this.assertFalse(this.driver.execute_script("return document.documentElement.outerHTML.includes('NEVER_')"));
    }
    test_changed_paths_survive_embedded_and_lowered_navigation() {
        for (const [fixture, address] of [['routes-plan', 'aws_route.default'], ['association-plan', 'aws_route_table_association.private']]) {
            const plan = JSON.parse(readFileSync(join(ROOT, `tests/fixtures/${fixture}.json`), 'utf8'));
            const resource = plan.resource_changes.find(r => r.address === address);
            resource.change.before = structuredClone(resource.change.after || {});
            resource.change.after = {...resource.change.before, audit_field: 'NEVER_BROWSER_VALUE'};
            this.load('-', {input_plan: plan});
            this.choose(address);
            this.find('#selection details summary').send_keys(Keys.SPACE);
            this.assertIn('$["audit_field"]', this.find('#selection').text);
            this.assertFalse(this.driver.execute_script("return document.documentElement.outerHTML.includes('NEVER_BROWSER_VALUE')"));
        }
    }
    test_section_navigation_uses_translated_bounds_without_resource_selection() {
        this.load('--state', 'one=tests/fixtures/viewer-plan.json', '--state', 'two=tests/fixtures/viewer-plan.json', '--omit-relationship-legend');
        const result = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const select = document.getElementById('section-destination');
            const sections = [...svg.querySelectorAll('[data-architecture], [data-annotation-section]')]
                .filter(el => !el.hasAttribute('data-architecture') || el.querySelector('[data-terraform-address]'))
                .filter(el => { const b = el.getBBox(); return b.width > 0 && b.height > 0; });
            return [...select.options].map((option, i) => {
                select.value = option.value;
                document.getElementById('section-go').click();
                const bounds = sections[i].getBoundingClientRect();
                const viewport = document.getElementById('viewport').getBoundingClientRect();
                return { label: option.textContent, fits: bounds.left >= viewport.left - 1 &&
                    bounds.right <= viewport.right + 1 && bounds.top >= viewport.top - 1 &&
                    bounds.bottom <= viewport.bottom + 1 };
            });
        `);
        this.assertTrue(result.length >= 4);
        this.assertTrue(result.every(item => item.fits));
        this.assertTrue(result.some(item => item.label.startsWith('one:')));
        this.assertTrue(result.some(item => item.label.startsWith('two:')));
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]').length, 0);
        this.assertEqual(this.find('#history-status').text, 'No selection history');
        this.load('tests/fixtures/components-plan.json');
        this.assertIn('Logical Components', this.find('#section-destination').text);
        this.load('tests/fixtures/viewer-plan.json');
        this.choose('aws_ecs_service.app');
        this.find('#section-go').send_keys(Keys.ENTER);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]').length, 0);
        this.assertIn('Selection 1 of 1', this.find('#history-status').text);
        this.driver.execute_script("document.querySelector('main').style.width = '600px'; document.querySelector('main').style.height = '400px'");
        this.find('#section-go').click();
        const resized = this.view_box();
        this.find('#zoom-in').click();
        this.assertNotEqual(this.view_box(), resized);
        this.find('#section-go').click();
        this.assertTrue(this.view_box().split(' ').every((value, i) => Math.abs(Number(value) - Number(resized.split(' ')[i])) < 0.001));
        this.load('-', { input_plan: { format_version: '1.2', resource_changes: [] } });
        this.assertFalse(this.find('#section-go').is_enabled());
    }
    test_basic_inventory_search_references_and_offline_export() {
        for (const mode of ['service-name']) {
            this.load('tests/fixtures/aws-basic-plan.json', '--icon-mode', mode);
            this.assertEqual(this.driver.execute_script("return JSON.parse(document.getElementById('viewer-data').textContent).length"), 10);
            const membership = this.choose('aws_identitystore_group_membership.operators');
            const reference = this.find(`[id="${membership}"] a[data-reference-attribute="member_id"]`);
            const target = reference.get_attribute('href').split('#').at(-1);
            this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", reference);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
            this.choose('aws_mq_broker.main');
            this.driver.execute_script(`
                document.getElementById('export-depth').value = '1';
                window.exportText = null;
                URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
                HTMLAnchorElement.prototype.click = function () {};
            `);
            this.find('#export-neighborhood').click();
            this.assertIn('download requested', this.find('#export-status').text);
            this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
            wait(() => this.driver.execute_script('return !!window.exportText'), 'AWS basic export');
            const exported = this.driver.execute_script(`
                const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
                return {text: window.exportText, invalid: doc.querySelectorAll('parsererror').length,
                    broken: [...doc.querySelectorAll('[href]')].filter(el => !doc.getElementById(el.getAttribute('href').slice(1))).length};
            `);
            this.assertEqual(exported.invalid, 0);
            this.assertEqual(exported.broken, 0);
            this.assertIn('aws_mq_broker.main', exported.text);
            this.assertNotIn('PRIVATE_', exported.text);
            this.assertIn(mode === 'icon' ? 'planorama-icon-aws-service-amazon-mq' : 'Amazon MQ', exported.text);
        }
    }
    test_spatial_types_search_reference_navigation_and_exports() {
        this.load('tests/fixtures/identity-providers-plan.json',
            '--spatial-type', 'aws_iam_role',
            '--spatial-type', 'aws_iam_openid_connect_provider',
            '--spatial-type', 'aws_iam_saml_provider');
        const selected = this.choose('aws_iam_role.workload');
        const reference = this.find(`[id="${selected}"] a[href]`);
        const target = reference.get_attribute('href').split('#').at(-1);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", reference);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
        for (const kind of ['neighborhood', 'viewport']) {
            this.driver.execute_script(`
                document.getElementById('export-depth').value = '1';
                window.beforeExport = document.querySelector('#viewport').innerHTML;
                window.exportText = null;
                URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
                HTMLAnchorElement.prototype.click = function () {};
            `);
            this.find('#export-' + kind).click();
            this.assertIn('download requested', this.find('#export-status').text);
            this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
            wait(() => this.driver.execute_script('return !!window.exportText'), 'Spatial export');
            const result = this.driver.execute_script(`
                const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
                return {
                    unchanged: window.beforeExport === document.querySelector('#viewport').innerHTML,
                    reference: doc.documentElement.textContent.includes('References: module.root.aws_iam_openid_connect_provider.workload'),
                    broken: [...doc.querySelectorAll('[href]')].filter(el => !doc.getElementById(el.getAttribute('href').slice(1))).length,
                    private: window.exportText.includes('PRIVATE_'),
                    invalid: doc.querySelectorAll('parsererror').length
                };
            `);
            this.assertTrue(result.unchanged);
            this.assertTrue(result.reference);
            this.assertEqual(result.broken, 0);
            this.assertEqual(result.invalid, 0);
            this.assertFalse(result.private);
        }
        this.load('tests/fixtures/identity-providers-plan.json', '--focus', 'aws_iam_role.workload', '--focus-depth', '0', '--spatial-type', 'aws_iam_role', '--spatial-type', 'aws_iam_openid_connect_provider');
        this.assertIn('Unavailable', this.find('#viewport').text);
        this.assertNotIn('PRIVATE_', this.find('#viewport').text);
    }
    test_neighborhood_export_preserves_presentations_and_removes_unrelated_resources() {
        for (const fixture of ['viewer', 'routes', 'association', 'deposed', 'aurora', 'efs', 'kms', 'encryption', 'secrets-manager', 'private-ca', 'acm', 'certificate-cards', 'glue', 'athena', 'organizations']) {
            this.load('--state', 'one=tests/fixtures/' + fixture + '-plan.json', '--state', 'two=tests/fixtures/' + fixture + '-plan.json');
            const candidates = this.driver.execute_script(`return [...document.querySelectorAll('#results button')].map(b => b.textContent)`);
            for (const address of candidates.slice(0, fixture === 'encryption' ? candidates.length : fixture === 'private-ca' ? 6 : 4)) {
                const result = this.driver.find_elements(By.CSS_SELECTOR, '#results button').find(b => b.text === address);
                result.click();
                this.driver.execute_script(`
                    document.getElementById('export-depth').value = '0';
                    window.beforeExport = document.querySelector('#viewport').innerHTML;
                    window.exportText = null; window.exportBlob = null;
                    URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
                    HTMLAnchorElement.prototype.click = function () {};
                `);
                this.find('#export-neighborhood').send_keys(Keys.ENTER);
                this.assertIn('download requested', this.find('#export-status').text);
                this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
                wait(() => this.driver.execute_script('return !!window.exportText'), 'neighborhood serialization');
                const checks = this.driver.execute_script(`
                    const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
                    const meta = JSON.parse(doc.querySelector('metadata').textContent);
                    const ids = [...doc.querySelectorAll('[id]')].map(el => el.id);
                    const paths = [...doc.querySelectorAll('path[data-edge-kind]')];
                    const live = document.querySelector('#viewport');
                    return {
                        unchanged: live.innerHTML === window.beforeExport,
                        duplicates: ids.length !== new Set(ids).size,
                        selected: meta.resources.includes(document.querySelector('[data-viewer-selected]').id),
                        foreignState: [...doc.querySelectorAll('[data-state-id]')].some(el => el.dataset.stateId !== document.querySelector('[data-viewer-selected]').closest('[data-state-id]').dataset.stateId),
                        broken: [...doc.querySelectorAll('[href]')].filter(el => !doc.getElementById(el.getAttribute('href').slice(1))).length,
                        invalid: doc.querySelectorAll('parsererror, script, [data-viewer-selected], [data-hotspot-overlay]').length,
                        count: meta.resources.length,
                        targets: meta.resources.every(id => !!doc.getElementById(id)),
                        resources: [...doc.querySelectorAll('[data-terraform-address][id], [data-source-identity][id]')].every(el => meta.resources.includes(el.id)),
                        masks: [...doc.querySelectorAll('[data-occluder]')].every(el => meta.resources.includes(el.dataset.occluder)),
                        context: JSON.parse(document.getElementById('viewer-data').textContent).filter(r => meta.resources.includes(r.id)).every(r => r.context.every(id => meta.resources.includes(id))),
                        paths: paths.every(path => [...live.querySelectorAll('path[data-edge-kind]')].some(original => original.getAttribute('d') === path.getAttribute('d') && original.dataset.source === path.dataset.source && original.dataset.target === path.dataset.target)),
                        headings: [...doc.querySelectorAll('[data-state-id]')].every(state => {
                            const heading = state.querySelector(':scope > [data-state-heading]');
                            const rect = heading?.querySelector('rect');
                            const box = doc.documentElement.viewBox.baseVal;
                            return !!rect && [...heading.querySelectorAll('text')].map(t => t.textContent).join('') === 'State: ' + state.dataset.stateId &&
                                +rect.getAttribute('y') >= box.y && +rect.getAttribute('y') + +rect.getAttribute('height') <= box.y + box.height;
                        }),
                        summary: doc.documentElement.textContent.includes('Original layout, no repacking')
                    };
                `);
                this.assertTrue(checks.unchanged); this.assertFalse(checks.duplicates); this.assertTrue(checks.selected);
                this.assertFalse(checks.foreignState); this.assertEqual(checks.broken, 0); this.assertEqual(checks.invalid, 0);
                this.assertTrue(checks.targets); this.assertTrue(checks.resources); this.assertTrue(checks.masks); this.assertTrue(checks.context);
                this.assertTrue(checks.paths); this.assertTrue(checks.summary); this.assertTrue(checks.headings);
            }
        }
    }
    test_neighborhood_outside_counts_by_depth() {
        const names = ['a','b','c'].map(n => 'terraform_data.' + n);
        this.load('-', {input_plan:{format_version:'1.2', resource_changes:names.map(address => ({address,type:'terraform_data'})),
            configuration:{root_module:{resources:names.map((address,i) => ({address,expressions:i ? {input:{references:[names[i-1]+'.output']}} : {}}))}}}});
        this.choose(names[1]);
        this.driver.execute_script("URL.createObjectURL = blob => { blob.text().then(s => window.countSvg = s); return 'blob:count'; }; HTMLAnchorElement.prototype.click = function() {}");
        for (const [depth, expected] of [[0, ['2']], [1, []]]) {
            this.driver.execute_script("window.countSvg = ''; document.getElementById('export-depth').value=arguments[0]", String(depth));
            this.find('#export-neighborhood').click();
            wait(() => this.driver.execute_script('return !!window.countSvg'), 'outside counts');
            this.assertEqual(this.driver.execute_script("const svg=new DOMParser().parseFromString(window.countSvg,'image/svg+xml'); return [...svg.querySelectorAll('[data-outside-relationships]')].map(el=>el.dataset.outsideRelationships)"), expected);
            if (depth === 0) {
                this.assertTrue(this.driver.execute_script(`
                    const frame = document.createElement('iframe');
                    document.body.append(frame);
                    try {
                        frame.contentDocument.body.innerHTML = window.countSvg;
                        const svg = frame.contentDocument.querySelector('svg');
                        const note = svg.querySelector('[data-outside-relationships]');
                        const bounds = note.getBBox(), view = svg.viewBox.baseVal;
                        const top = note.getBoundingClientRect().top;
                        return bounds.x >= view.x && bounds.x + bounds.width <= view.x + view.width &&
                            bounds.y >= view.y && bounds.y + bounds.height <= view.y + view.height &&
                            [...svg.querySelectorAll('text')].every(label => label === note || label.getBoundingClientRect().bottom <= top) &&
                            !note.textContent.includes(arguments[0]) && !note.textContent.includes(arguments[1]);
                    } finally {
                        frame.remove();
                    }
                `, names[0], names[2]));
            }
        }
    }
    test_neighborhood_cross_state_scope_filtering_and_cancellation() {
        this.load('--state', 'producer=tests/fixtures/multi/producer.json', '--state', 'consumer=tests/fixtures/multi/consumer.json', '--remote-state', 'consumer:data.terraform_remote_state.network=producer');
        this.driver.execute_script(`
            const path = document.querySelector('path[data-cross-state]');
            document.getElementById(path.dataset.source).dispatchEvent(new MouseEvent('click', {bubbles:true}));
            URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
            HTMLAnchorElement.prototype.click = function () {};
        `);
        this.find('#export-neighborhood').click();
        this.assertIn('download requested', this.find('#export-status').text);
        this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
        wait(() => this.driver.execute_script('return !!window.exportText'), 'cross-state export');
        const checks = this.driver.execute_script(`
            const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
            const meta = JSON.parse(doc.querySelector('metadata').textContent);
            return {states: doc.querySelectorAll('[data-state-id]').length, paths: doc.querySelectorAll('[data-cross-state]').length,
                remote: meta.relationships.some(edge => edge.provenance.some(p => p.kind === 'remote-state')),
                dangling: [...doc.querySelectorAll('[href]')].some(el => !doc.getElementById(el.getAttribute('href').slice(1)))};
        `);
        this.assertEqual(checks.states, 2); this.assertGreater(checks.paths, 0); this.assertTrue(checks.remote); this.assertFalse(checks.dangling);
        const standalone = join(this.temp, 'neighborhood.svg');
        writeFileSync(standalone, this.driver.execute_script('return window.exportText'));
        this.driver.get(pathToFileURL(standalone).href);
        this.assertEqual(this.driver.execute_script('return document.documentElement.localName'), 'svg');
        this.load('tests/fixtures/viewer-plan.json', '--focus', 'aws_ecs_service.app', '--focus-depth', '0');
        this.find('#export-neighborhood').click();
        this.assertIn('Select a resource', this.find('#export-status').text);
        this.find('#results button').click();
        this.driver.execute_script(`
            URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
            HTMLAnchorElement.prototype.click = function () {};
        `);
        this.find('#export-neighborhood').click();
        this.assertIn('download requested', this.find('#export-status').text);
        this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
        wait(() => this.driver.execute_script('return !!window.exportText'), 'filtered export');
        this.assertTrue(this.driver.execute_script(`
            const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
            const source = new Set(JSON.parse(document.getElementById('viewer-data').textContent).map(r => r.id));
            return JSON.parse(doc.querySelector('metadata').textContent).resources.every(id => source.has(id));
        `));
        this.driver.execute_script(`
            const selected = document.querySelector('[data-viewer-selected]');
            selected.getBBox = () => { throw new Error('Geometry unavailable'); };
            for (const el of selected.querySelectorAll('*')) if (el.getBBox) el.getBBox = selected.getBBox;
            window.exportBlob = null;
        `);
        this.find('#export-neighborhood').click();
        this.assertIn('Export cancelled', this.find('#export-status').text);
        this.assertIsNone(this.driver.execute_script('return window.exportBlob'));
    }
    test_viewport_export_is_standalone_and_preserves_live_view() {
        for (const fixture of ['viewer', 'routes', 'association', 'deposed', 'efs']) {
            this.load('--state', 'one=tests/fixtures/' + fixture + '-plan.json', '--state', 'two=tests/fixtures/' + fixture + '-plan.json', '--html-diagnostics');
            this.find('#results button').send_keys(Keys.ENTER);
            this.find('#zoom-in').click();
            this.driver.execute_script(`
                window.beforeExport = document.querySelector('#viewport').innerHTML;
                URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
                HTMLAnchorElement.prototype.click = function () { window.exportName = this.download; };
            `);
            this.find('#export-viewport').send_keys(Keys.ENTER);
            this.assertIn('download requested', this.find('#export-status').text);
            this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
            wait(() => this.driver.execute_script('return !!window.exportText'), 'export serialization');
            const result = this.driver.execute_script(`
                const exported = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
                const live = document.querySelector('#viewport > svg');
                return {
                    unchanged: window.beforeExport === document.querySelector('#viewport').innerHTML,
                    viewBox: exported.documentElement.getAttribute('viewBox') === live.getAttribute('viewBox'),
                    invalid: exported.querySelectorAll('parsererror, script, foreignObject, [data-viewer-selected], [data-impact-hop], [data-hotspot-overlay]').length,
                    dangling: [...exported.querySelectorAll('[href]')].filter(el => !exported.getElementById(el.getAttribute('href').slice(1))).length,
                    paths: [...exported.querySelectorAll('path[data-edge-kind]')].map(el => [el.getAttribute('d'), el.getAttribute('stroke'), el.getAttribute('marker-end')]),
                    originalPaths: [...live.querySelectorAll('path[data-edge-kind]')].map(el => [el.getAttribute('d'), el.getAttribute('stroke'), el.getAttribute('marker-end')]),
                    name: window.exportName,
                    imageRoles: [exported.documentElement, ...exported.querySelectorAll('svg svg')].every(el => el.getAttribute('role') === 'img'),
                    imageNames: [exported.documentElement, ...exported.querySelectorAll('svg svg')].map(el => el.getAttribute('aria-labelledby') || el.getAttribute('aria-label'))
                };
            `);
            this.assertTrue(result.unchanged); this.assertTrue(result.viewBox);
            this.assertEqual(result.invalid, 0); this.assertEqual(result.dangling, 0);
            this.assertEqual(result.paths, result.originalPaths);
            this.assertEqual(result.name, 'planorama-viewport.svg');
            this.assertTrue(result.imageRoles);
            this.assertEqual(result.imageNames, ['Current viewport; content outside this viewBox is intentionally cropped. Selection and diagnostic overlays are omitted.', 'State: one', 'State: two']);
            const exportedFile = join(this.temp, 'export.svg');
            writeFileSync(exportedFile, this.driver.execute_script('return window.exportText'));
            this.driver.get(pathToFileURL(exportedFile).href);
            this.assertEqual(this.driver.execute_script('return document.documentElement.localName'), 'svg');
        }
        this.load('tests/fixtures/viewer-plan.json');
        this.driver.execute_script('URL.createObjectURL = undefined');
        this.find('#export-viewport').click();
        this.assertIn('unsupported', this.find('#export-status').text);
        this.driver.execute_script("URL.createObjectURL = () => { throw new Error('download denied'); }");
        this.find('#export-viewport').click();
        this.assertIn('download denied', this.find('#export-status').text);
        this.load('-', {input_plan: {format_version: '1.2', resource_changes: [{address: 'test.item["url(foo)"]', type: 'test'}]}});
        this.driver.execute_script(`
            URL.createObjectURL = () => 'blob:export-test';
            HTMLAnchorElement.prototype.click = function () {};
        `);
        this.find('#export-viewport').click();
        this.assertIn('download requested', this.find('#export-status').text);
        this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const clone = svg.cloneNode.bind(svg);
            svg.cloneNode = deep => { const copy = clone(deep); copy.setAttribute('filter', 'URL(https://invalid.example/filter)'); return copy; };
        `);
        this.find('#export-viewport').click();
        this.assertIn('Unavailable SVG definition', this.find('#export-status').text);
    }
    test_copy_native_address_success_rejection_and_unavailable() {
        let address = 'module.demo["日本語"].test.item["a\\\"b"]';
        let plan = {'format_version': '1.2', 'resource_changes': [ {'address': address, 'type': 'test', 'deposed': 'old'}]};
        this.load('-', { input_plan: plan });
        this.find('#results button').send_keys(Keys.ENTER);
        this.assertEqual(this.find('.copy-identity textarea').get_attribute('value'), address);
        this.assertIn('deposed: old', this.find('.copy-identity').text);
        let before = this.view_box();
        for (const mode of ['success', 'rejected', 'unavailable']) {
            this.driver.execute_script(`
                window.copied = null;
                const mode = arguments[0];
                Object.defineProperty(navigator, 'clipboard', {configurable: true, value:
                    mode === 'unavailable' ? undefined : {writeText: async text => {
                        if (mode === 'rejected') throw new Error('denied');
                        window.copied = text;
                    }}});
            `, mode);
            this.find('.copy-identity button').send_keys(Keys.ENTER);
            if (mode == 'success') {
                this.assertEqual(this.driver.execute_script('return window.copied'), address);
                this.assertIn('address copied', this.find('.copy-identity [role=status]').text);
            }
            else {
                this.assertIn('manually', this.find('.copy-identity [role=status]').text);
                this.assertEqual(this.driver.execute_script('return document.activeElement.value'), address);
                this.assertEqual(this.driver.execute_script('return document.activeElement.selectionEnd'), len(address));
            }
            this.assertEqual(before, this.view_box());
        }
        this.find('#clear').click();
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '.copy-identity'), []);
        this.load('-', '--address-format', 'terraform', { input_plan: plan });
        this.find('#results button').send_keys(Keys.ENTER);
        this.assertEqual(this.find('.copy-identity textarea').get_attribute('value'), address);
        this.driver.execute_script("Object.defineProperty(navigator, 'clipboard', {configurable: true, value: {writeText: () => new Promise((resolve, reject) => {window.rejectCopy = reject;})}})");
        this.find('.copy-identity button').click();
        this.find('#clear').click();
        this.driver.execute_script("window.rejectCopy(new Error('late rejection'))");
        this.assertEqual(this.find('#selection').text, '');
        this.assertEqual(this.driver.switch_to.active_element.get_attribute('id'), 'clear');
    }
    test_copy_targets_cover_resource_presentations_and_relationship_roles() {
        for (const fixture of ['viewer', 'routes', 'association', 'deposed']) {
            this.load('--state', 'one=tests/fixtures/' + fixture + '-plan.json', '--state', 'two=tests/fixtures/' + fixture + '-plan.json');
            let buttons = this.driver.find_elements(By.CSS_SELECTOR, '#results button');
            for (const result of buttons) {
                result.click();
                let selected = this.find('[data-viewer-selected]');
                let native = selected.get_attribute('data-terraform-address') || selected.get_attribute('data-source-address');
                this.assertEqual(this.find('.copy-identity textarea').get_attribute('value'), native);
                this.assertIn('State: ' + selected.find_element(By.XPATH, './ancestor::*[@data-state-id]').get_attribute('data-state-id'), this.find('.copy-identity').text);
            }
            let relationships = this.driver.find_elements(By.CSS_SELECTOR, '[data-relationship-entry] [data-relationship-select]');
            if (relationships.length) {
                relationships[0].send_keys(Keys.ENTER);
                let groups = this.driver.find_elements(By.CSS_SELECTOR, '.copy-identity');
                this.assertTrue(groups);
                this.assertTrue(groups.every(group => group.text.includes('Endpoint resource') || group.text.includes('Provenance resource')));
                let names = [];
                for (const group of groups) {
                    let name = group.find_element(By.TAG_NAME, 'button').accessible_name;
                    this.assertIn(group.find_element(By.TAG_NAME, 'textarea').get_attribute('value'), name);
                    this.assertIn(group.find_element(By.TAG_NAME, 'p').text, name);
                    names.push(name);
                }
                this.assertEqual(len(names), len(new Set(names)));
            }
        }
    }
    test_search_facets_combine_reset_and_preserve_selection_and_geometry() {
        let actions = [['create', ['create']], ['update', ['update']], ['delete', ['delete']], ['replace', ['delete', 'create']], ['read', ['read']], ['unchanged', ['no-op']], ['other', ['unexpected']]];
        let plan = {'format_version': '1.2', 'resource_changes': actions.map(([name, action]) => ({address: 'test.' + name, type: 'test', provider_name: 'example.com/a/test', change: {actions: action}}))};
        plan.resource_changes.push(...[ {'address': 'test.create', 'type': 'test', 'provider_name': 'example.com/b/test', 'deposed': 'old', 'change': {'actions': ['create']}}, {'address': 'data.test.lookup', 'type': 'test', 'mode': 'data', 'provider_name': 'example.com/b/test', 'change': {'actions': ['read']}}]);
        let path = join(this.temp, 'facets.json');
        writeFileSync(path, JSON.stringify(plan));
        this.load('--state', 'one=' + String(path), '--state', 'two=' + String(path));
        let geometry = "return [...document.querySelectorAll('#viewport svg *')].map(e=>['d','x','y','width','height','transform'].map(a=>e.getAttribute(a)))";
        let before = this.driver.execute_script(geometry);
        this.assertEqual(this.find('#result-count').text, '18 of 18 resources');
        Select(this.find('#search-state')).select_by_visible_text('two');
        for (const [action, _] of actions) {
            Select(this.find('#search-action')).select_by_value(action);
            let expected = ['create', 'read'].includes(action) ? 2 : 1;
            this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '#results button')), expected);
        }
        Select(this.find('#search-action')).select_by_value('create');
        Select(this.find('#search-type')).select_by_visible_text('test · example.com/b/test');
        this.find('#search').send_keys('old', Keys.ARROW_DOWN);
        this.driver.switch_to.active_element.send_keys(Keys.ENTER);
        let selected = this.find('[data-viewer-selected]').get_attribute('id');
        this.assertIn('two:', this.find('#selection h2').text);
        this.assertIn('deposed: old', this.find('#selection h2').text);
        let box = this.view_box();
        Select(this.find('#search-action')).select_by_value('read');
        this.assertIn('0 of 18', this.find('#result-count').text);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
        this.assertEqual(this.view_box(), box);
        this.find('#search-reset').send_keys(Keys.ENTER);
        this.assertEqual(this.find('#result-count').text, '18 of 18 resources');
        this.assertEqual(this.driver.switch_to.active_element.get_attribute('id'), 'search');
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
        this.assertEqual(this.driver.execute_script(geometry), before);
        this.find('#search').send_keys('data.test.lookup');
        Select(this.find('#search-state')).select_by_visible_text('one');
        this.find('#search').send_keys(Keys.ENTER);
        this.assertIn('data', this.find('#selection h2').text);
    }
    test_search_facets_include_lowered_resources_and_never_restore_cli_exclusions() {
        this.load('tests/fixtures/association-plan.json');
        Select(this.find('#search-type')).select_by_visible_text('aws_route_table_association · registry.terraform.io/hashicorp/aws');
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, '#results button'));
        this.find('#search').send_keys(Keys.ENTER);
        this.assertIn('Rendered relationships from this resource', this.find('#selection').text);
        let plan = {'format_version': '1.2', 'resource_changes': Array.from({length: 105}, (_, i) => ({address: 'aws_iam_role.item' + i, type: 'aws_iam_role', change: {actions: i === 0 ? ['create'] : ['no-op']}}))};
        this.load('-', { input_plan: plan });
        this.assertEqual(this.find('#result-count').text, '105 of 105 resources');
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '#results button')), 105);
        Select(this.find('#search-action')).select_by_value('unchanged');
        this.assertEqual(this.find('#result-count').text, '104 of 105 resources');
        this.find('#search').send_keys(Keys.ARROW_DOWN);
        this.driver.switch_to.active_element.send_keys(Keys.END, Keys.ENTER);
        this.assertIn('unchanged', this.find('#selection').text.toLowerCase());
        for (const flags of [['--changed-only',], ['--focus', 'aws_iam_role.item0', '--focus-depth', '0']]) {
            this.load('-', ...flags, { input_plan: plan });
            this.find('#search-reset').click();
            this.assertEqual(this.find('#result-count').text, '1 of 1 resources');
            Select(this.find('#search-action')).select_by_value('unchanged');
            this.assertIn('0 of 1', this.find('#result-count').text);
        }
    }
    test_selection_history_restores_resources_relationships_provenance_and_viewports() {
        this.load('tests/fixtures/association-plan.json', '--html-diagnostics', '--html-semantic-diagnostics');
        this.assertFalse(this.find('#selection-back').is_enabled());
        this.assertFalse(this.find('#selection-forward').is_enabled());
        let visits = [];
        for (const address of ['aws_subnet.private', 'aws_route_table.private']) {
            let selected = this.choose(address);
            this.find('#zoom-in').click();
            this.find('[data-viewer-selected]').send_keys(Keys.ARROW_RIGHT);
            visits.push([selected, this.view_box()]);
        }
        this.find('[data-relationship-entry] [data-relationship-select]').send_keys(Keys.ENTER);
        this.find('#zoom-out').click();
        visits.push([this.find('[data-viewer-selected]').get_attribute('id'), this.view_box()]);
        this.find('#selection ul button').send_keys(Keys.ENTER);
        visits.push([this.find('[data-viewer-selected]').get_attribute('id'), this.view_box()]);
        this.find('#impact-associations').click();
        this.find('#impact-explore').click();
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]'));
        for (const [selected, box] of visits.slice(0, -1).reverse()) {
            this.find('#selection-back').send_keys(Keys.ENTER);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
            this.assertEqual(this.driver.switch_to.active_element.get_attribute('id'), selected);
            this.assertEqual(this.view_box(), box);
            this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop], [data-impact-edge]'));
        }
        this.assertFalse(this.find('#selection-back').is_enabled());
        for (const [selected, box] of visits.slice(1)) {
            this.find('#selection-forward').send_keys(Keys.ENTER);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), selected);
            this.assertEqual(this.view_box(), box);
        }
        this.assertFalse(this.find('#selection-forward').is_enabled());
        this.choose('aws_route_table_association.private');
        let provenance = this.find('[data-viewer-selected]').get_attribute('id');
        this.find('#selection-back').click();
        this.find('#hotspot-toggle').click();
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, '[data-hotspot-overlay]'));
        this.find('#selection-forward').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), provenance);
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-hotspot-overlay]'));
        this.find('#selection-back').click();
        this.find('#semantic-toggle').click();
        this.find('#selection-forward').click();
        this.assertEqual(this.find('#semantic-toggle').get_attribute('aria-expanded'), 'false');
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), provenance);
    }
    test_selection_history_branching_bounds_missing_targets_and_keyboard_reset() {
        this.load('--state', 'one=tests/fixtures/deposed-plan.json', '--state', 'two=tests/fixtures/deposed-plan.json');
        let resources = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-data').textContent)");
        let old = resources.find(r => r['state'] == 'one' && r['deposed']);
        let current = resources.find(r => r['state'] == 'one' && !r['deposed'] && r['address'] == old['address']);
        let other = resources.find(r => r['state'] == 'two' && r['deposed'] == old['deposed'] && r['address'] == old['address']);
        const click_id = (identifier) => {
            this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", identifier);
        }
        for (const resource of [old, current, other]) {
            click_id(resource['id']);
        }
        this.assertIn('3 of 3', this.find('#history-status').text);
        click_id(other['id']);
        this.find('#zoom-in').click();
        this.assertIn('3 of 3', this.find('#history-status').text);
        this.find('#selection-back').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), current['id']);
        click_id(current['id']);
        this.assertIn('2 of 3', this.find('#history-status').text);
        this.assertTrue(this.find('#selection-forward').is_enabled());
        this.find('#selection-back').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), old['id']);
        this.find('#search-reset').click();
        this.find('#fit').click();
        this.assertTrue(this.find('#selection-forward').is_enabled());
        click_id(other['id']);
        this.assertIn('2 of 2', this.find('#history-status').text);
        this.assertFalse(this.find('#selection-forward').is_enabled());
        let prevented = this.driver.execute_script(`
            const event = new KeyboardEvent('keydown', {key:'ArrowLeft', altKey:true, bubbles:true, cancelable:true});
            document.querySelector('[data-viewer-selected]').dispatchEvent(event);
            return event.defaultPrevented;
        `);
        this.assertFalse(prevented);
        this.driver.execute_script("document.getElementById(arguments[0]).remove()", old['id']);
        this.find('#selection-back').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), other['id']);
        this.assertFalse(this.find('#selection-back').is_enabled());
        this.find('#clear').click();
        this.assertEqual(this.find('#history-status').text, 'No selection history');
        this.driver.execute_script(`
            for (let i=0; i<105; i++) document.getElementById(arguments[i%2]).dispatchEvent(new MouseEvent('click', {bubbles:true}));
        `, current['id'], other['id']);
        this.assertEqual(this.find('#history-status').text, 'Selection 100 of 100');
        this.find('#search').send_keys(Keys.ESCAPE);
        this.assertFalse(this.find('#selection-back').is_enabled());
        this.assertFalse(this.find('#selection-forward').is_enabled());
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]'));
    }
    test_service_names_have_space_in_named_state_resource_rows() {
        this.load('--state', 'services=tests/fixtures/data-icons-plan.json', '--state', 'builtin=tests/fixtures/terraform-plan.json', '--icon-mode', 'service-name');
        let result = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const viewport = document.querySelector('#viewport');
            svg.setAttribute('viewBox', \`0 0 \${viewport.clientWidth} \${viewport.clientHeight}\`);
            const labels = [...svg.querySelectorAll('[data-service-name]')];
            const overlaps = [];
            for (const label of labels) {
                const row = label.closest('[data-action-section], [data-terraform-address]');
                const a = label.getBoundingClientRect();
                for (const other of row.querySelectorAll('text')) {
                    if (other === label) continue;
                    const b = other.getBoundingClientRect();
                    if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0.1 &&
                        Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.1) {
                        overlaps.push([label.textContent, other.textContent]);
                    }
                }
            }
            return {count: labels.length, overlaps,
                    symbols: svg.querySelectorAll('symbol, image').length};
        `);
        this.assertGreater(result['count'], 10);
        this.assertEqual(result['overlaps'], []);
        this.assertEqual(result['symbols'], 0);
    }
    test_headers_without_role_marks_keep_resource_selection() {
        this.load('tests/fixtures/role-shapes-plan.json');
        this.assertEqual(this.driver.execute_script('return document.querySelectorAll("#viewport [data-role-shape]").length'), 0);
        const selected = this.choose('aws_s3_bucket.archive');
        const badge = this.driver.execute_script(`
            const row = document.getElementById(arguments[0]);
            const background = row.querySelector('[data-service-badge]');
            const text = row.querySelector('[data-service-name]');
            return [background.dataset.serviceCategory, getComputedStyle(background).fill, getComputedStyle(text).fill, text.textContent];
        `, selected);
        this.assertEqual(badge, ['storage', 'rgb(226, 232, 240)', 'rgb(15, 23, 42)', 'S3']);
    }
    test_resource_labels_are_large_readable_and_right_aligned() {
        this.load('tests/fixtures/service-labels-plan.json');
        const result = this.driver.execute_script(`
            const badges = [...document.querySelectorAll('#viewport [data-service-badge]')];
            const problems = [];
            for (const badge of badges) {
                const row = badge.parentElement;
                const a = badge.getBoundingClientRect();
                const action = [...row.children].find(e => e.tagName === 'text' && !e.hasAttribute('data-service-name') && (e.getAttribute('font-size') === '11' || e.hasAttribute('data-action-heading')));
                if (!action || Number(action.getAttribute('y')) !== Number(badge.getAttribute('y')) + 20) problems.push('action row: ' + badge.dataset.displayName);
                const frame = [...row.children].find(e => e.tagName === 'rect' && !e.hasAttribute('data-service-badge'));
                if (frame) {
                    const f = frame.getBoundingClientRect();
                    if (a.left <= f.left || a.right >= f.right || a.top <= f.top || a.bottom >= f.bottom) problems.push('frame: ' + badge.dataset.displayName);
                }
                for (const text of row.querySelectorAll(':scope > text, :scope > [data-external] text')) {
                    const b = text.getBoundingClientRect();
                    if (text.hasAttribute('data-service-name')) {
                        if (getComputedStyle(text).fontSize !== '18px' || b.left < a.left - 0.1 || b.right > a.right + 0.1 || b.top < a.top - 0.1 || b.bottom > a.bottom + 0.1) problems.push(text.textContent);
                    } else if (Math.min(a.right,b.right)>Math.max(a.left,b.left)+0.1 && Math.min(a.bottom,b.bottom)>Math.max(a.top,b.top)+0.1) problems.push(text.textContent);
                }
            }
            return {problems, names: badges.map(b => b.dataset.displayName)};
        `);
        this.assertEqual(result.problems, []);
        this.assertIn('Subnet', result.names);
        this.assertIn('VPC', result.names);
        this.assertIn('IAM Role', result.names);
        this.choose('aws_iam_role.worker');
        this.assertEqual(this.driver.execute_script(`return [...document.querySelector('[data-viewer-selected]').closest('[data-action-section]').querySelectorAll('[data-service-badge]')].map(b => [b.dataset.displayName, getComputedStyle(b).fill])`), [['IAM Role', 'rgb(226, 232, 240)']]);
    }
    test_specific_labels_omit_types_without_losing_search_or_selection_metadata() {
        const address = 'module.db.aws_db_instance.main';
        this.load('-', {input_plan: {format_version: '1.2', resource_changes: [
            {address, type: 'aws_db_instance', change: {actions: ['create']}},
            {address: 'aws_db_option_group.options', type: 'aws_db_option_group', change: {actions: ['create']}},
        ]}});
        const selected = this.choose('aws_db_instance');
        const result = this.driver.execute_script(`
            const card = document.getElementById(arguments[0]);
            const data = JSON.parse(document.getElementById('viewer-data').textContent).find(r => r.id === arguments[0]);
            return {
                heading: [...card.querySelectorAll('[data-resource-type-heading]')].map(n => n.textContent).join(''),
                label: card.querySelector('[data-service-badge]').dataset.displayName,
                address: card.dataset.terraformAddress,
                metadata: data
            };
        `, selected);
        this.assertEqual(result.heading, 'create');
        this.assertEqual(result.label, 'RDS Instance');
        this.assertEqual(result.address, address);
        this.assertEqual(result.metadata.type, 'aws_db_instance');
        this.assertIn('aws_db_instance', this.find('#selection').text);
        this.choose('aws_db_option_group');
        this.assertIn('aws_db_option_group', this.find('#viewport').text);
    }
    test_logical_labels_are_shared_and_contained_in_action_sections() {
        for (const fixture of ['logical-actions', 'service-labels', 'aurora', 'certificate-cards']) {
            this.load('tests/fixtures/' + fixture + '-plan.json');
            const problems = this.driver.execute_script(`
                const problems = [];
                for (const section of document.querySelectorAll('#viewport [data-action-section]')) {
                    const badges = [...section.querySelectorAll('[data-service-badge]')];
                    if (badges.length !== 1 || badges[0].parentElement !== section) problems.push('shared label');
                    for (const row of section.querySelectorAll('[data-placement="logical"]')) {
                        if (row.querySelector('[data-service-badge]')) problems.push('repeated label');
                    }
                }
                for (const badge of document.querySelectorAll('#viewport [data-service-badge]')) {
                    const owner = badge.parentElement;
                    let frame = [...owner.children].find(e => e.tagName === 'rect' && !e.hasAttribute('data-service-badge'));
                    if (!frame && owner.id) frame = document.querySelector('[data-container="' + owner.id + '"] rect, [data-member-cluster="' + owner.id + '"] rect, [data-route-table="' + owner.id + '"] rect');
                    if (!frame) { problems.push('missing frame: ' + badge.dataset.displayName); continue; }
                    const a = badge.getBoundingClientRect(), f = frame.getBoundingClientRect();
                    if (a.left <= f.left || a.right >= f.right || a.top <= f.top || a.bottom >= f.bottom) problems.push('outside frame: ' + badge.dataset.displayName);
                    for (const text of owner.querySelectorAll('text')) {
                        const b = text.getBoundingClientRect();
                        if (text.hasAttribute('data-service-name') && text.parentElement === owner) {
                            if (b.left < a.left || b.right > a.right || b.top < a.top || b.bottom > a.bottom) problems.push('label text: ' + text.textContent);
                        } else if (Math.min(a.right,b.right) > Math.max(a.left,b.left) + 0.1 && Math.min(a.bottom,b.bottom) > Math.max(a.top,b.top) + 0.1) problems.push('overlap: ' + text.textContent);
                    }
                }
                return problems;
            `);
            this.assertEqual(problems, []);
        }
    }
    test_coverage_summary_is_absent_from_empty_and_single_resource_diagrams() {
        for (const changes of [[], [{"address": "terraform_data.one", "type": "terraform_data"}]]) {
            this.load('-', {input_plan: {"format_version": "1.2", "resource_changes": changes}});
            this.assertFalse(this.driver.execute_script("return !!document.querySelector('[data-view-coverage]')"));
            this.assertNotIn('Diagram Coverage', this.find('#viewport > svg').text);
        }
    }
    test_hidden_relationship_legend_reclaims_space_and_keeps_annotations_clear() {
        this.load('tests/fixtures/routes-plan.json', '--no-omit-relationship-legend');
        let [full_height, full_legend] = this.driver.execute_script("return [document.querySelector('#viewport > svg').viewBox.baseVal.height, +document.querySelector('#relationship-legend rect').getAttribute('height')]");
        this.load('tests/fixtures/routes-plan.json', '--hide-relationship-legend');
        let compact = this.driver.execute_script(`
            const svg = document.querySelector('#viewport > svg');
            const actions = document.querySelector('#relationship-actions');
            const bounds = actions.getBoundingClientRect();
            const annotations = [...svg.querySelectorAll('[data-annotation-section]')];
            const overlap = annotations.some(n => n.getBoundingClientRect().top < bounds.bottom);
            const outside = [...actions.querySelectorAll('text')].some(n => {
                const b = n.getBoundingClientRect();
                return b.left < bounds.left || b.right > bounds.right || b.top < bounds.top || b.bottom > bounds.bottom;
            });
            return {height: svg.viewBox.baseVal.height, legend: +actions.querySelector('rect').getAttribute('height'),
                    overlap, outside, entries: svg.querySelectorAll('[data-relationship-entry]').length,
                    explanations: svg.querySelectorAll('[data-legend-entry]').length};
        `);
        this.assertEqual(full_height - compact['height'], full_legend - compact['legend']);
        this.assertGreater(full_height, compact['height']);
        this.assertFalse(compact['overlap']);
        this.assertFalse(compact['outside']);
        this.assertGreater(compact['entries'], 0);
        this.assertEqual(compact['explanations'], 0);
        this.load('tests/fixtures/routes-plan.json', '--omit-relationship-legend');
        this.assertEqual(this.driver.execute_script("return document.querySelector('#viewport > svg').viewBox.baseVal.height"), full_height - full_legend - 12);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '#relationship-legend, #relationship-actions'), []);
        this.assertEqual(this.driver.execute_script("return document.querySelectorAll('[data-relationship-entry]').length"), compact['entries']);
        const omittedBox = this.view_box();
        this.find('#zoom-in').click();
        this.find('#fit').click();
        this.assertEqual(this.view_box(), omittedBox);
        this.find('#search').send_keys('aws_route.');
        wait(() => this.driver.find_elements(By.CSS_SELECTOR, '#results button').length > 0, 'omitted legend search');
        this.find('#results button').click();
        this.assertGreater(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]').length, 0);
        this.driver.execute_script(`
            window.exportText = null;
            URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
            HTMLAnchorElement.prototype.click = function () {};
        `);
        this.find('#export-viewport').click();
        this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
        wait(() => this.driver.execute_script('return !!window.exportText'), 'omitted legend export');
        this.assertTrue(this.driver.execute_script(`
            const doc = new DOMParser().parseFromString(window.exportText, 'image/svg+xml');
            return !doc.querySelector('#relationship-legend, #relationship-actions') &&
                doc.documentElement.getAttribute('viewBox') === document.querySelector('#viewport > svg').getAttribute('viewBox');
        `));
    }
    test_semantic_diagnostics_navigate_all_resource_presentations_and_reset() {
        for (const [fixture, address] of [['containment', 'aws_instance.app'], ['logical-regions', 'aws_iam_policy'], ['routes', 'aws_route.'], ['association', 'aws_route_table_association.private']]) {
            this.load('--state', 'one=tests/fixtures/' + fixture + '-plan.json', '--state', 'two=tests/fixtures/' + fixture + '-plan.json', '--html-semantic-diagnostics');
            let before = this.driver.execute_script("return [...document.querySelectorAll('path[data-edge-kind]')].map(p=>p.outerHTML)");
            this.find('#semantic-toggle').send_keys(Keys.ENTER);
            this.find('#semantic-search').send_keys('two ' + address);
            let button = this.find('#semantic-list button');
            this.assertIn('two:', button.text);
            button.send_keys(Keys.ENTER);
            let selected = this.find('[data-viewer-selected]');
            this.assertEqual(selected.find_element(By.XPATH, './ancestor::*[@data-state-id]').get_attribute('data-state-id'), 'two');
            this.assertEqual(this.find('#semantic-toggle').get_attribute('aria-expanded'), 'false');
            this.assertEqual(this.driver.switch_to.active_element.get_attribute('id'), selected.get_attribute('id'));
            this.find('#clear').click();
            this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]'), []);
            this.assertEqual(before, this.driver.execute_script("return [...document.querySelectorAll('path[data-edge-kind]')].map(p=>p.outerHTML)"));
        }
    }
    test_semantic_filters_deposed_identity_bounds_unavailable_and_safe_text() {
        let hostile = 'test.item["</script><script>alert(1)</script>"]';
        let plan = {'format_version': '1.2', 'resource_changes': [ {'address': hostile, 'type': 'test'}, {'address': hostile, 'type': 'test', 'deposed': 'old'}, {'address': 'test.dynamic', 'type': 'test'}], 'configuration': {'root_module': {'resources': [ {'address': 'test.dynamic', 'expressions': { 'input': {'references': ['each.value']}, 'missing': {'references': ['test.absent.id']}}}]}}};
        this.load('-', '--html-semantic-diagnostics', { input_plan: plan });
        this.find('#semantic-toggle').click();
        this.find('#semantic-search').send_keys('old');
        this.find('#semantic-list button').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-deposed-key'), 'old');
        this.find('#semantic-toggle').click();
        this.find('#semantic-search').clear();
        Select(this.find('#semantic-category')).select_by_value('dynamic');
        this.assertIn('dynamic_instance_selection', this.find('#semantic-list').text);
        this.assertNotIn('unsupported_classification', this.find('#semantic-list').text);
        Select(this.find('#semantic-category')).select_by_value('unresolved');
        this.assertIn('unresolved_reference', this.find('#semantic-list').text);
        this.find('#semantic-list button').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), 'test.dynamic');
        this.find('#semantic-toggle').click();
        this.find('#semantic-search').send_keys(Keys.ESCAPE);
        this.assertEqual(this.find('#semantic-toggle').get_attribute('aria-expanded'), 'false');
        function alter(document) {
            let start = document.indexOf('<script id="viewer-semantic-diagnostics" type="application/json">');
            let payload_start = document.indexOf('>', start) + 1;
            let end = document.indexOf('</script>', payload_start);
            let payload = JSON.parse(document.slice(payload_start, end));
            let record = {...payload.records[0], address: 'missing.resource'};
            Object.assign(payload, {records: Array(110).fill(record), total: 115, omitted: 5, records_complete: false});
            return document.slice(0, payload_start) + JSON.stringify(payload).replaceAll('<', '\\u003c') + document.slice(end);
        }
        this.load('-', '--html-semantic-diagnostics', { input_plan: plan, transform: alter });
        this.find('#semantic-toggle').click();
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '#semantic-list li')), 100);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '#semantic-list button'), []);
        this.assertIn('navigation unavailable', this.find('#semantic-list').text);
        this.assertIn('10 hidden by list limit', this.find('#semantic-status').text);
        this.assertIn('5 omitted', this.find('#semantic-status').text);
        this.load('examples/plan.json');
        this.assertFalse(this.find('#semantic-toggle').is_enabled());
    }
    test_ambiguous_semantic_reason_navigates_its_source_without_guessing_endpoint() {
        let plan = {'format_version': '1.2', 'resource_changes': [ {'address': 'aws_vpc.a', 'type': 'aws_vpc'}, {'address': 'aws_vpc.b', 'type': 'aws_vpc'}, {'address': 'aws_subnet.ambiguous', 'type': 'aws_subnet'}], 'configuration': {'root_module': {'resources': [ {'address': 'aws_subnet.ambiguous', 'expressions': { 'vpc_id': {'references': ['aws_vpc.a.id', 'aws_vpc.b.id']}}}]}}};
        this.load('-', '--html-semantic-diagnostics', '--html-diagnostics', { input_plan: plan });
        this.find('#semantic-toggle').click();
        Select(this.find('#semantic-category')).select_by_value('ambiguous');
        this.assertIn('ambiguous_containment_parent', this.find('#semantic-list').text);
        this.assertIn('Attribute: vpc_id', this.find('#semantic-list').text);
        this.find('#semantic-list button').click();
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), 'aws_subnet.ambiguous');
    }
    search(text) {
        let field = this.find('#search');
        field.clear();
        field.send_keys(text);
        return this.driver.find_elements(By.CSS_SELECTOR, '#results button');
    }
    choose(text) {
        let matches = this.search(text);
        this.assertTrue(matches, text);
        matches[0].click();
        return this.find('#viewport [data-viewer-selected]').get_attribute('id');
    }
    test_azurerm_examples_offline() {
        const subnet = 'azurerm_subnet.workload';
        const nic = 'azurerm_network_interface.web';
        const vm = 'azurerm_linux_virtual_machine.web';
        for (const name of ['network', 'captured']) {
            for (const format of ['svg', 'html']) {
                this.driver.get(pathToFileURL(join(ROOT, 'examples/azurerm', name + '.' + format)).href);
                const kind = name === 'network' ? 'connection' : 'containment';
                const edges = this.driver.execute_script(`
                    const address = id => document.getElementById(id).dataset.terraformAddress;
                    return [...document.querySelectorAll('[data-edge-kind="' + arguments[0] + '"]')]
                        .map(edge => [address(edge.dataset.source), address(edge.dataset.target)]);
                `, kind);
                const expected = name === 'network' ? [[subnet,nic],[nic,vm]] : [
                    ['azurerm_resource_group.demo','azurerm_virtual_network.demo'],
                    ['azurerm_virtual_network.demo','azurerm_subnet.demo'],
                ];
                this.assertEqual(edges.sort(), expected.sort());
                if (format === 'html') {
                    const address = name === 'network' ? nic : 'azurerm_subnet.demo';
                    this.choose(address);
                    this.assertEqual(this.find('#viewport [data-viewer-selected]').get_attribute('data-terraform-address'), address);
                }
                this.check_logs();
            }
        }
    }
    test_mixed_azure_network_and_grant_offline() {
        const expected = [
            ['containment','azurerm_virtual_network.workload','azapi_resource.apps'],
            ['containment','azurerm_virtual_network.peer','azapi_resource.peer_apps'],
            ['connection','azapi_resource.apps','azurerm_network_interface.web'],
            ['association','azurerm_role_assignment.subnet_reader','data.azuread_group.operators'],
            ['association','azurerm_role_assignment.subnet_reader','azapi_resource.apps'],
        ];
        for (const format of ['svg','html']) {
            this.driver.get(pathToFileURL(join(ROOT,'examples/azurerm/mixed.' + format)).href);
            const actual = this.driver.execute_script(`
                const svg = document.querySelector('[data-architecture-id]').ownerSVGElement;
                const address = id => document.getElementById(id).dataset.terraformAddress;
                return [...svg.querySelectorAll('[data-edge-kind]')].map(edge => [edge.dataset.edgeKind,address(edge.dataset.source),address(edge.dataset.target)]);
            `);
            this.assertEqual(actual.sort(),expected.sort());
            if (format === 'html') {
                this.choose('azurerm_role_assignment.subnet_reader');
                this.assertEqual(this.find('#viewport [data-viewer-selected]').get_attribute('data-terraform-address'),'azurerm_role_assignment.subnet_reader');
            }
        }
    }
    check_kubernetes_example(name, associations, inspect) {
        for (const format of ['svg', 'html']) {
            const file = join(ROOT, 'examples/kubernetes', name + '.' + format);
            this.driver.get(pathToFileURL(file).href);
            const edges = this.driver.execute_script(`
                const svg = document.querySelector('[data-architecture-id]').ownerSVGElement;
                const address = id => document.getElementById(id).getAttribute('data-terraform-address');
                return [...svg.querySelectorAll('path[data-edge-kind="association"]')].map(path =>
                    [address(path.dataset.source), address(path.dataset.target)]);
            `);
            this.assertEqual(edges.sort(), [...associations].sort());
            if (format === 'html') inspect();
        }
    }
    test_kubernetes_provider_aliases_example() {
        const scopes = ['east', 'west'];
        const routes = scopes.map(alias => ['kubernetes_service_v1.' + alias, 'kubernetes_deployment_v1.' + alias]);
        this.check_kubernetes_example('provider-aliases', routes, () => {
            for (const [service, deployment] of routes) {
                this.choose(service);
                this.assertIn(deployment, this.find('#selection').text);
                this.choose(deployment);
                this.assertIn(service, this.find('#selection').text);
            }
        });
    }
    test_kubernetes_endpoint_slice_example() {
        const service = 'kubernetes_service_v1.catalog', endpoint = 'kubernetes_endpoint_slice_v1.manual';
        this.check_kubernetes_example('endpoint-slice', [[service, endpoint]], () => {
            this.choose(service);
            this.assertIn(endpoint, this.find('#selection').text);
            this.choose('kubernetes_deployment_v1.catalog');
            this.assertNotIn(service, this.find('#selection').text);
        });
    }
    test_kubernetes_manifest_labels_example() {
        const manifest = 'kubernetes_manifest.api', labels = 'kubernetes_labels.ownership';
        for (const format of ['svg', 'html']) {
            const file = join(ROOT, 'examples/kubernetes/manifest-labels.' + format);
            this.driver.get(pathToFileURL(file).href);
            const owner = '[data-terraform-address="' + manifest + '"]';
            const member = '[data-terraform-address="' + labels + '"]';
            this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, member).length, 1);
            this.assertEqual(this.find(owner + ' ' + member).get_attribute('data-member-owner'), manifest);
            this.assertIn('Partial management', this.find(owner).text);
            if (format === 'html') {
                this.choose(manifest);
                this.find(owner + ' ' + member).send_keys(Keys.ENTER);
                this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), labels);
                this.assertIn(labels, this.find('#selection').text);
            }
        }
    }
    test_kubernetes_admission_webhook_example() {
        const webhook = 'kubernetes_validating_webhook_configuration_v1.validation';
        const service = 'kubernetes_service_v1.admission', deployment = 'kubernetes_deployment_v1.validator';
        this.check_kubernetes_example('admission-webhook', [[webhook, service], [service, deployment]], () => {
            this.choose(webhook);
            this.assertIn(service, this.find('#selection').text);
            this.choose(service);
            this.assertIn(deployment, this.find('#selection').text);
        });
    }
    test_kubernetes_network_policy_example() {
        const policy = 'kubernetes_network_policy_v1.ingress';
        for (const [scope, targets] of [['backend', ['backend']], ['all', ['backend', 'frontend']]]) {
            const edges = targets.map(target => [policy, 'kubernetes_deployment_v1.' + target]);
            this.check_kubernetes_example('network-policy-' + scope, edges, () => {
                this.choose(policy);
                for (const [, deployment] of edges) this.assertIn(deployment, this.find('#selection').text);
            });
        }
    }
    test_maintained_kubernetes_ingress_example() {
        const input = 'tests/fixtures/kubernetes/ingress.json';
        const ingress = 'kubernetes_ingress_v1.entry';
        const service = 'kubernetes_service_v1.api';
        const api = 'kubernetes_deployment_v1.api';
        for (const format of ['svg', 'html']) {
            const file = join(ROOT, 'examples/kubernetes/ingress.' + format);
            const output = execFileSync(BINARY, [input, '--format', format, '-o', '-'], {cwd: ROOT, encoding: 'utf8'});
            const canonical = format === 'svg' ? output : output.replace(/(<script id="viewer-generation" type="application\/json">[^\n]*?"revision":)"[a-f0-9]+(?:-dirty)?"/, '$1null');
            const saved = readFileSync(file, 'utf8');
            this.assertTrue(saved === canonical, 'Maintained ' + format + ' must match the CLI');
            const standalone = join(this.temp, 'ingress.' + format);
            writeFileSync(standalone, saved);
            this.driver.get(pathToFileURL(standalone).href);
            const result = this.driver.execute_script(`
                const svg = document.querySelector('svg [data-architecture-id]').ownerSVGElement;
                const nodes = new Map([...svg.querySelectorAll('[data-architecture-id][data-terraform-address]')].map(node => [node.dataset.architectureId, node.dataset.terraformAddress]));
                const relations = JSON.parse(svg.querySelector('#architecture-relationships').textContent);
                return {routes: relations.filter(r => r.kind === 'association').map(r => [nodes.get(r.from), nodes.get(r.to), r.directionality]).sort(),
                    path: svg.textContent.includes('api.example.test /api → api-service port http'), selector: svg.textContent.includes('app=api')};
            `);
            this.assertEqual(result, {routes: [[ingress, 'kubernetes_secret_v1.tls', 'directed'], [ingress, service, 'directed'], [service, api, 'directed']], path:true, selector:true});
            if (format === 'html') {
                this.choose(api);
                this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), api);
            }
        }
    }
    test_maintained_multi_account_example_search_selection_and_fit() {
        this.driver.get(pathToFileURL(join(ROOT, 'examples/multi-account/diagram.html')).href);
        this.overview_frame();
        this.assertLessEqual(this.driver.find_elements(By.CSS_SELECTOR, '#overview-shapes rect').length, 256);
        this.driver.execute_script(`window.largeOverviewShapes=[...document.querySelectorAll('#overview-shapes rect')];window.largeDiagram=document.querySelector('#viewport > svg').innerHTML;`);
        const timing = this.driver.execute_script(`const start=performance.now(); for(let i=0;i<100;i++)document.getElementById('overview-map').dispatchEvent(new KeyboardEvent('keydown',{key:i%2?'ArrowLeft':'ArrowRight',cancelable:true}));return performance.now()-start;`);
        console.log('Large overview: 100 navigation updates in ' + timing.toFixed(1) + ' ms; at most 256 outlines');
        this.driver.drag(this.find('#overview-map'), 30, 25); this.overview_frame();
        this.assertTrue(this.driver.execute_script(`return window.largeOverviewShapes.every((el,i)=>el===document.querySelectorAll('#overview-shapes rect')[i]) && window.largeDiagram===document.querySelector('#viewport > svg').innerHTML;`));
        this.find('#fit').click();
        let before = this.view_box();
        let matches = this.search('module.network.aws_vpc.main');
        this.assertEqual(len(matches), 3);
        let selected = new Set();
        for (const state of ['application-a', 'application-b', 'shared-services']) {
            selected.add(this.choose(state + ':module.network.aws_vpc.main'));
            this.assertEqual(this.driver.execute_script("return document.querySelector('[data-viewer-selected]').closest('[data-state-id]').dataset.stateId"), state);
        }
        this.assertEqual(len(selected), 3);
        this.choose('application-a:aws_s3_bucket.regional_archive');
        this.find('#zoom-in').click();
        this.assertNotEqual(before, this.view_box());
        this.find('#fit').click();
        this.assertEqual(before, this.view_box());
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-account-panel]')), 0);
    }
    test_diagnostics_overlay_uses_report_regions_and_resets() {
        this.load('--state', 'one=tests/fixtures/components-plan.json', '--state', 'two=tests/fixtures/components-plan.json', '--html-diagnostics');
        let data = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-diagnostics').textContent)");
        this.assertGreater(data['total'], 0);
        this.assertLessEqual(len(data['hotspots']), 200);
        let before = this.driver.execute_script("return [...document.querySelectorAll('path[data-edge-kind]')].map(p=>p.outerHTML)");
        let toggle = this.find('#hotspot-toggle');
        toggle.send_keys(Keys.ENTER);
        let rect = this.find('[data-hotspot-overlay] rect');
        this.assertEqual(Number(rect.get_attribute('x')), data['hotspots'][0]['bounds'][0] - 6);
        this.assertEqual(Number(rect.get_attribute('y')), data['hotspots'][0]['bounds'][1] - 6);
        const overlays = this.driver.execute_script("return [...document.querySelectorAll('[data-hotspot-overlay]')].map(el=>el.outerHTML)");
        this.find('#overview-map').send_keys(Keys.ARROW_RIGHT); this.overview_frame();
        this.assertEqual(this.driver.execute_script("return [...document.querySelectorAll('[data-hotspot-overlay]')].map(el=>el.outerHTML)"), overlays);
        let rects = this.driver.find_elements(By.CSS_SELECTOR, '[data-hotspot-overlay] rect');
        this.assertEqual(len(rects), len(data['hotspots']));
        for (const [rect, hotspot] of rects.map((rect, i) => [rect, data.hotspots[i]])) {
            this.assertEqual(Number(rect.get_attribute('y')), hotspot['bounds'][1] - 6);
        }
        this.find('#hotspot-list button').click();
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, '[data-hotspot-overlay]'));
        this.assertEqual(this.driver.switch_to.active_element.tag_name, 'button');
        this.find('#clear').click();
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-hotspot-overlay]'), []);
        this.assertEqual(before, this.driver.execute_script("return [...document.querySelectorAll('path[data-edge-kind]')].map(p=>p.outerHTML)"));
        this.choose('one:');
        this.assertEqual(toggle.get_attribute('aria-pressed'), 'false');
        this.load('examples/plan.json', '--changed-only', '--html-diagnostics');
        this.find('#hotspot-toggle').click();
        this.load('examples/plan.json');
        this.assertFalse(this.find('#hotspot-toggle').is_enabled());
        this.assertIn('unavailable', this.find('#hotspot-status').text);
    }
    test_offline_keyboard_search_zoom_pan_clear_and_fit() {
        this.load('examples/plan.json');
        let before = this.view_box();
        let search = this.find('#search');
        search.send_keys(Keys.ARROW_DOWN);
        this.assertEqual(this.driver.switch_to.active_element.tag_name, 'button');
        this.driver.switch_to.active_element.send_keys(Keys.ENTER);
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]'));
        let focused = this.view_box();
        this.assertNotEqual(before, focused);
        this.find('#zoom-in').click();
        this.assertNotEqual(focused, this.view_box());
        this.driver.execute_script("document.getElementById('viewport').focus()");
        this.driver.switch_to.active_element.send_keys(Keys.ARROW_RIGHT, Keys.ESCAPE);
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected], [data-viewer-edge], [data-viewer-related]'));
        this.find('#fit').click();
        this.assertEqual(before, this.view_box());
        let viewport = this.find('#viewport');
        this.driver.drag(viewport, 90, 40);
        this.assertNotEqual(before, this.view_box());
    }
    test_rendered_edge_semantics_and_bundles_survive_selection() {
        for (const fixture of ['examples/bundling-plan.json', 'tests/fixtures/aws-relationships-plan.json']) {
            this.load(fixture);
            let script = "return Array.from(document.querySelectorAll('path[data-edge-kind]')).map(e => [e.getAttribute('d'),e.getAttribute('stroke'),e.getAttribute('stroke-dasharray'),e.getAttribute('marker-end'),e.dataset.directionality,e.dataset.source,e.dataset.target])";
            let before = this.driver.execute_script(script);
            let edges = this.driver.find_elements(By.CSS_SELECTOR, 'path[data-edge-kind][data-source]');
            this.assertTrue(edges);
            for (const edge of edges) {
                let source = edge.get_attribute('data-source');
                this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", source);
                let direction = edge.get_attribute('data-directionality');
                this.assertTrue(this.driver.execute_script("return getComputedStyle(arguments[0]).filter.includes('drop-shadow')", edge));
                this.assertEqual(edge.get_attribute('data-viewer-edge'), direction === 'directed' ? 'outgoing' : 'undirected');
                this.assertIn(direction === 'directed' ? 'Outgoing rendered edges' : 'Undirected rendered relationships', this.find('#selection').text);
                this.assertEqual(before, this.driver.execute_script(script));
            }
        }
    }
    test_component_membership_and_reference_navigation_are_separate() {
        this.load('tests/fixtures/components-plan.json');
        let scope = this.driver.find_elements(By.CSS_SELECTOR, '[data-component-scope]').map(n => n.get_attribute('textContent')).join('');
        this.assertIn('Multi-region', scope);
        for (const label of ['ap-northeast-1', 'us-east-1', 'Region: unknown']) {
            this.assertIn(label, scope);
        }
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-component-member]')), 3);
        this.choose('aws_lb.app');
        this.assertIn('Logical Component membership', this.find('#selection').text);
        this.find('#selection h3:last-of-type + ul button').click();
        this.assertIn('Component members', this.find('#selection').text);
        this.find('#selection button').click();
        this.assertTrue(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'));
        this.load('tests/fixtures/viewer-plan.json');
        let reference = this.find('a[data-reference-attribute]');
        let owner = this.driver.execute_script("return arguments[0].closest('[data-viewer-target]').id", reference);
        this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", owner);
        this.assertIn('Uses / reference targets', this.find('#selection').text);
        let target = this.driver.execute_script("return arguments[0].getAttribute('href').slice(1)", reference);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", reference);
        this.assertEqual(target, this.find('[data-viewer-selected]').get_attribute('id'));
    }
    test_named_states_and_cross_state_direction() {
        this.load('--state', 'producer=tests/fixtures/multi/producer.json', '--state', 'consumer=tests/fixtures/multi/consumer.json', '--remote-state', 'consumer:data.terraform_remote_state.network=producer');
        let edge = this.find('path[data-cross-state]');
        for (const [endpoint, direction] of [['source', 'outgoing'], ['target', 'incoming']]) {
            this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", edge.get_attribute('data-' + endpoint));
            this.assertEqual(edge.get_attribute('data-viewer-edge'), direction);
        }
        this.assertTrue(this.search('producer'));
        this.assertTrue(this.search('producer').every(b => b.text.includes('producer:')));
    }
    test_long_named_heading_survives_navigation_and_viewport_export() {
        const state = 'W'.repeat(64);
        this.load('--state', state + '=tests/fixtures/association-plan.json');
        const original = this.view_box();
        const choice = this.find('#results button');
        choice.click();
        this.assertEqual(this.driver.execute_script("return document.querySelector('[data-viewer-selected]').closest('[data-state-id]').dataset.stateId"), state);
        this.find('#fit').click();
        this.assertEqual(this.view_box(), original);
        this.driver.execute_script(`
            window.exportText = null;
            URL.createObjectURL = blob => { window.exportBlob = blob; return 'blob:export-test'; };
            HTMLAnchorElement.prototype.click = function () {};
        `);
        this.find('#export-viewport').click();
        this.driver.execute_script('window.exportBlob.text().then(text => { window.exportText = text; })');
        wait(() => this.driver.execute_script('return !!window.exportText'), 'named heading viewport export');
        const exported = join(this.temp, 'named-heading.svg');
        writeFileSync(exported, this.driver.execute_script('return window.exportText'));
        this.driver.get(pathToFileURL(exported).href);
        const result = this.driver.execute_script(`
            const heading = document.querySelector('[data-state-heading]');
            const rect = heading.querySelector('rect').getBBox();
            const box = document.documentElement.viewBox.baseVal;
            const texts = [...heading.querySelectorAll('text')];
            return {name:texts.map(text => text.textContent).join(''), lines:texts.length,
                inside: rect.x >= box.x && rect.y >= box.y && rect.x + rect.width <= box.x + box.width && rect.y + rect.height <= box.y + box.height,
                clipped: texts.some(text => { const b = text.getBBox(); return b.x < rect.x || b.y < rect.y || b.x + b.width > rect.x + rect.width || b.y + b.height > rect.y + rect.height; }),
                broken:[...document.querySelectorAll('[href]')].some(el => !document.getElementById(el.getAttribute('href').slice(1)))};
        `);
        this.assertEqual(result.name, 'State: ' + state);
        this.assertGreater(result.lines, 1);
        this.assertTrue(result.inside); this.assertFalse(result.clipped); this.assertFalse(result.broken);
    }
    test_impact_shows_direction_cycles_and_mixed_paths_together() {
        const plan = {format_version:'1.2', resource_changes:['origin','up','down','cycle','peer'].map(name => ({
            address:'aws_instance.' + name, type:'aws_instance', change:{actions:['create']}
        })), configuration:{root_module:{resources:[
            ['origin',['up','cycle']], ['cycle',['origin']], ['down',['origin']], ['peer',['up']]
        ].map(([name, refs]) => ({address:'aws_instance.' + name, expressions:{input:{references:refs.map(r => 'aws_instance.' + r + '.id')}}}))}}};
        this.load('-', {input_plan:plan});
        this.choose('aws_instance.origin');
        Select(this.find('#impact-direction')).select_by_value('both');
        this.find('#impact-explore').click();
        const roles = this.driver.execute_script("return Object.fromEntries([...document.querySelectorAll('[data-impact-hop]')].map(el => [el.dataset.terraformAddress,el.dataset.impactDirection]))");
        this.assertEqual(roles, {'aws_instance.up':'upstream', 'aws_instance.down':'downstream', 'aws_instance.cycle':'both', 'aws_instance.peer':'related'});
        this.assertIn('Both directions', this.find('#impact-results').text);
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, 'path[data-impact-direction="upstream"]'));
        this.assertTrue(this.driver.find_elements(By.CSS_SELECTOR, 'path[data-impact-direction="downstream"]'));
        Select(this.find('#impact-direction')).select_by_value('upstream');
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-direction]'));
    }
    test_impact_dependency_depth_direction_keyboard_and_reset() {
        let plan = {'format_version': '1.2', 'resource_changes': [['a', 'create'], ['b', 'update'], ['c', 'delete']].map(([name, action]) => ({address: 'aws_instance.' + name, type: 'aws_instance', change: {actions: [action]}})), 'configuration': {'root_module': {'resources': [['b', 'a'], ['c', 'b']].map(([name, dependency]) => ({address: 'aws_instance.' + name, expressions: {input: {references: ['aws_instance.' + dependency + '.id']}}}))}}};
        this.load('-', { input_plan: plan });
        this.choose('aws_instance.a');
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]'), []);
        Select(this.find('#impact-depth')).select_by_value('1');
        this.find('#impact-explore').send_keys(Keys.ENTER);
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]')), 1);
        this.assertIn('aws_instance.b', this.find('#impact-results').text);
        Select(this.find('#impact-depth')).select_by_value('2');
        this.find('#impact-explore').click();
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop="2"]')), 1);
        this.assertIn('delete', this.find('#impact-results').text);
        this.choose('aws_instance.c');
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]'), []);
        Select(this.find('#impact-direction')).select_by_value('upstream');
        this.find('#impact-explore').click();
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]')), 2);
        this.assertIn('Potentially related resources', this.find('#impact-status').text);
        this.search('aws_instance.b');
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]'), []);
        this.find('#impact-explore').click();
        this.find('#impact-explore').send_keys(Keys.ESCAPE);
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop], [data-impact-edge]'), []);
        this.load('-', '--focus', 'aws_instance.b', '--focus-depth', '0', { input_plan: plan });
        this.choose('aws_instance.b');
        this.find('#impact-explore').click();
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]'), []);
        this.assertIn('filtered/unavailable', this.find('#impact-status').text);
        let plan_path = join(this.temp, 'chain.json');
        writeFileSync(plan_path, JSON.stringify(plan));
        this.load('--state', 'one=' + String(plan_path), '--state', 'two=' + String(plan_path));
        this.choose('one:aws_instance.a');
        this.find('#impact-explore').click();
        let related = this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]');
        this.assertEqual(len(related), 2);
        for (const node of related) {
            this.assertEqual(this.driver.execute_script("return arguments[0].closest('[data-state-id]').dataset.stateId", node), 'one');
        }
    }
    test_impact_associations_and_cross_state_metadata() {
        this.load('tests/fixtures/association-plan.json');
        let edge = this.find('path[data-edge-kind="association"]');
        this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", edge.get_attribute('data-source'));
        this.find('#impact-explore').click();
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]')), 0);
        this.find('#impact-associations').click();
        this.find('#impact-explore').click();
        this.assertGreater(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-impact-hop]')), 0);
        this.assertIn('non-causal', this.find('#impact').text);
        this.load('--state', 'producer=tests/fixtures/multi/producer.json', '--state', 'consumer=tests/fixtures/multi/consumer.json', '--remote-state', 'consumer:data.terraform_remote_state.network=producer');
        edge = this.find('path[data-cross-state]');
        let target = edge.get_attribute('data-target');
        this.driver.execute_script("document.getElementById(arguments[0]).dispatchEvent(new MouseEvent('click', {bubbles:true}))", edge.get_attribute('data-source'));
        this.find('#impact-explore').click();
        this.assertTrue(this.driver.execute_script("return document.getElementById(arguments[0]).hasAttribute('data-impact-hop')", target));
        this.assertIn('consumer:', this.find('#impact-results').text);
    }
    test_lowered_resource_search_highlights_only_its_parallel_relationship() {
        let plan = JSON.parse(readFileSync(join(ROOT, 'tests/fixtures/association-plan.json'), 'utf8'));
        let second = 'aws_route_table_association.second';
        plan.resource_changes.push({...plan.resource_changes.at(-1), address: second,
            change: {...plan.resource_changes.at(-1).change, actions: ['update']}});
        let config = {...plan.configuration.root_module.resources.at(-1), address: second};
        plan['configuration']['root_module']['resources'].push(config);
        this.load('-', { input_plan: plan });
        this.choose(second);
        this.assertIn('Rendered relationships from this resource', this.find('#selection').text);
        let paths = this.driver.find_elements(By.CSS_SELECTOR, 'path[data-viewer-edge]');
        this.assertEqual(len(paths), 1);
        this.assertIn(second, paths[0].find_element(By.TAG_NAME, 'title').get_attribute('textContent'));
        let before = this.driver.execute_script("return Array.from(document.querySelectorAll('path[data-edge-kind]')).map(e=>[e.getAttribute('d'),e.getAttribute('stroke'),e.getAttribute('stroke-dasharray'),e.getAttribute('marker-end')])");
        let entry = this.find('[data-relationship-entry="2"]');
        let text = entry.find_elements(By.TAG_NAME, 'tspan').map(n => n.get_attribute('textContent')).join('');
        this.assertIn('Resource scope: Region: us-east-1', text);
        this.assertIn('aws_route_table.private · Region: us-east-1', text);
        let number = entry.find_element(By.CSS_SELECTOR, '[data-relationship-select]');
        this.driver.execute_script('arguments[0].focus()', number);
        number.send_keys(Keys.ENTER);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), entry.get_attribute('id'));
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, 'path[data-viewer-edge]')), 1);
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-relationship-marker] [data-viewer-related]')), 2);
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '#selection ul button')), 2);
        this.find('#selection button').click();
        this.assertTrue(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'));
        this.find('#clear').click();
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, 'path[data-viewer-edge]')), 0);
        let after = this.driver.execute_script("return Array.from(document.querySelectorAll('path[data-edge-kind]')).map(e=>[e.getAttribute('d'),e.getAttribute('stroke'),e.getAttribute('stroke-dasharray'),e.getAttribute('marker-end')])");
        this.assertEqual(before, after);
    }
    test_subscription_navigation_retains_provenance_and_endpoint_direction() {
        this.check_messaging_navigation('sns-subscriptions', 'aws_sns_topic_subscription.jobs', 'subscription');
    }
    test_event_source_navigation_retains_provenance_and_endpoint_direction() {
        this.check_messaging_navigation('event-sources', 'aws_lambda_event_source_mapping.jobs', 'eventsource');
    }
    test_event_target_navigation_retains_provenance_and_endpoint_direction() {
        this.check_messaging_navigation('eventbridge-targets', 'aws_cloudwatch_event_target.jobs', 'eventtarget');
    }
    check_messaging_navigation(fixture, address, kind) {
        this.load(`tests/fixtures/${fixture}-plan.json`);
        this.choose(address);
        let paths = this.driver.find_elements(By.CSS_SELECTOR, `path[data-viewer-edge][data-edge-kind="${kind}"]`);
        this.assertEqual(len(paths), 1);
        this.assertEqual(paths[0].get_attribute('data-directionality'), 'directed');
        let marker = this.find('[data-relationship-marker] a');
        this.driver.execute_script('arguments[0].dispatchEvent(new MouseEvent("click", {bubbles:true,cancelable:true}))', marker);
        let entry = this.find('[data-viewer-selected]');
        this.assertTrue(entry.get_attribute('data-relationship-entry'));
        let link = entry.find_element(By.CSS_SELECTOR, '[data-relationship-endpoint]');
        this.driver.execute_script('arguments[0].dispatchEvent(new MouseEvent("click", {bubbles:true,cancelable:true}))', link);
        this.assertTrue(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'));
    }
    test_number_selection_stays_within_its_state() {
        this.load('--state', 'one=tests/fixtures/association-plan.json', '--state', 'two=tests/fixtures/association-plan.json');
        for (const state of ['one', 'two']) {
            let marker = this.find(`[data-state-id="${state}"] [data-relationship-marker] a`);
            this.driver.execute_script('arguments[0].focus()', marker);
            marker.send_keys(Keys.SPACE);
            this.assertEqual(this.driver.execute_script("return document.querySelector('[data-viewer-selected]').closest('[data-state-id]').dataset.stateId"), state);
            let selected_states = this.driver.execute_script("return Array.from(document.querySelectorAll('[data-viewer-related], [data-viewer-edge]')).map(e=>e.closest('[data-state-id]').dataset.stateId)");
            this.assertTrue(selected_states);
            this.assertEqual(new Set(selected_states), new Set([state]));
            this.find('#search').send_keys('x');
            const guides = this.driver.find_elements(By.CSS_SELECTOR, '.endpoint-guides button');
            this.assertTrue(guides);
            this.assertTrue(guides.every(button => button.text.includes(state + ':')));
            guides[0].send_keys(Keys.ENTER);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'),
                this.driver.execute_script('return document.activeElement.dataset.terraformAddress'));
            this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, '.endpoint-guides button'), []);
        }
    }
    test_logical_action_sections_preserve_selection_and_cli_filtering() {
        let fixture = 'tests/fixtures/logical-actions-plan.json';
        this.load(fixture);
        let sections = this.driver.find_elements(By.CSS_SELECTOR, '[data-resource-type="aws_iam_policy"] [data-action-section]');
        this.assertEqual(sections.map(n => n.get_attribute('data-action-section')), ['create', 'update', 'delete', 'replace', 'read', 'unchanged', 'other']);
        this.assertIn('Create (2)', sections[0].get_attribute('textContent'));
        this.assertTrue(this.driver.execute_script(`
            return Array.from(document.querySelectorAll('[data-action-section]')).every(section => {
                const border = section.querySelector(':scope > rect').getBoundingClientRect();
                return Array.from(section.querySelectorAll('[data-placement="logical"]')).every(row => {
                    const bounds = row.getBoundingClientRect();
                    return bounds.left >= border.left && bounds.right <= border.right + 0.1 &&
                           bounds.top >= border.top && bounds.bottom <= border.bottom + 0.1;
                });
            });
        `));
        let explanation = this.driver.find_elements(By.CSS_SELECTOR, '[data-role-explanation]').map(n => n.get_attribute('textContent')).join('');
        this.assertIn('Role: Policy', explanation);
        this.assertIn('Role: Controller', explanation);
        this.choose('aws_iam_policy.update');
        this.assertEqual(this.driver.execute_script("return document.querySelector('[data-viewer-selected]').closest('[data-action-section]').dataset.actionSection"), 'update');
        this.load(fixture, '--changed-only');
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-action-section="unchanged"]'));
        this.assertFalse(this.search('aws_iam_policy.unchanged'));
        this.load(fixture, '--focus', 'aws_iam_policy.create_a', '--focus-depth', '0');
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-action-section]')), 1);
        this.assertIn('Create (1)', this.find('[data-action-section]').get_attribute('textContent'));
        this.assertFalse(this.search('aws_iam_policy.create_b'));
    }
    test_iam_memberships_and_direct_policies_keep_search_and_links() {
        this.load('tests/fixtures/iam-plan.json', '--icon-mode', 'service-name');
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-placement="logical"]')), 11);
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-role="identity"]')), 3);
        this.assertIn('AWS Identity and Access Management', this.driver.page_source);
        this.assertNotIn('PRIVATE_', this.driver.page_source);
        this.choose('aws_iam_group_membership.team');
        const row = this.find('[data-viewer-selected]');
        this.assertIn('Member users', row.get_attribute('textContent'));
        const link = this.find('[data-viewer-selected] a[data-reference-attribute="users"]');
        const target = link.get_attribute('href').split('#').at(-1);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
        this.choose('aws_iam_group_policy_attachment.read');
        this.assertEqual(this.driver.execute_script("return document.querySelector('[data-viewer-selected]').closest('[data-action-section]').dataset.actionSection"), 'update');
        this.load('tests/fixtures/iam-plan.json', '--focus', 'aws_iam_group_membership.team', '--focus-depth', '0');
        this.assertIn('Unavailable', this.find('#viewport').text);
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '#viewport a[href]')), 0);
    }
    test_organizations_root_provenance_and_offline_navigation() {
        this.load('tests/fixtures/organizations-plan.json', '--icon-mode', 'service-name');
        this.assertNotIn('PRIVATE_', this.driver.page_source);
        this.assertIn('AWS Organizations', this.driver.page_source);
        this.choose('aws_organizations_organizational_unit.engineering');
        const link = this.find('[data-viewer-selected] a[data-reference-attribute="parent_id"]');
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-component-kind'), 'organization_root');
        this.assertIn('Source Organization', this.find('#selection').text);
        this.choose('aws_organizations_organization.main');
        this.assertIn('Derived Roots', this.find('#selection').text);
        this.assertNotIn('Logical Component membership', this.find('#selection').text);
        this.load('tests/fixtures/organizations-plan.json', '--focus', 'aws_organizations_organizational_unit.engineering', '--focus-depth', '0');
        this.assertIn('Unavailable', this.find('#viewport').text);
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-component-kind="organization_root"]'));
        this.load('--state', 'one=tests/fixtures/organizations-plan.json', '--state', 'two=tests/fixtures/organizations-plan.json');
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-component-kind="organization_root"]')), 2);
        this.assertTrue(this.driver.execute_script("return Array.from(document.querySelectorAll('a[data-reference-attribute=parent_id]')).every(a => { const target = document.getElementById(a.getAttribute('href').slice(1)); return target && target.closest('[data-state-id]') === a.closest('[data-state-id]'); })"));
    }
    test_identity_provider_references_preserve_offline_navigation() {
        this.load('tests/fixtures/identity-providers-plan.json', '--icon-mode', 'service-name');
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-role="identity"]')), 5);
        this.assertIn('Role: Identity', this.find('#viewport').text);
        this.assertNotIn('Role: Policy', this.find('#viewport').text);
        this.assertIn('AWS Identity and Access Management', this.driver.page_source);
        this.assertNotIn('PRIVATE_', this.driver.page_source);
        for (const suffix of ['workload', 'workforce']) {
            this.choose('aws_iam_role.' + suffix);
            const link = this.find('[data-viewer-selected] a[data-reference-attribute="assume_role_policy"]');
            const target = link.get_attribute('href').split('#').at(-1);
            this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-placement'), 'logical');
            this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-role'), 'identity');
        }
        this.choose('aws_iam_role.literal');
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected] a[data-reference-attribute]'));
        this.load('tests/fixtures/identity-providers-plan.json', '--focus', 'aws_iam_role.workload', '--focus-depth', '0');
        this.assertIn('Unavailable', this.find('#viewport').text);
    }
    test_organization_policy_attachments_keep_identity_and_root_navigation() {
        this.load('tests/fixtures/organization-policies-plan.json');
        this.assertNotIn('PRIVATE_', this.driver.page_source);
        this.choose('aws_organizations_policy.guardrails');
        this.assertIn('SERVICE_CONTROL_POLICY (SCP)', this.find('[data-viewer-selected]').text);
        this.choose('aws_organizations_policy.tags');
        this.assertIn('TAG_POLICY', this.find('[data-viewer-selected]').text);
        this.choose('aws_organizations_policy_attachment.root');
        const link = this.find('[data-viewer-selected] a[data-reference-attribute="target_id"]');
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-component-kind'), 'organization_root');
        this.assertEqual(len(this.search('aws_organizations_policy_attachment.')), 4);
        this.load('tests/fixtures/organization-policies-plan.json', '--focus', 'aws_organizations_policy_attachment.account', '--focus-depth', '0');
        this.assertIn('Unavailable', this.find('#viewport').text);
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, '#viewport a[data-reference-attribute]'));
    }
    test_verified_organization_account_scope_navigation_preserves_json_unknown() {
        this.driver.get(pathToFileURL(join(ROOT, 'examples/organization-deployments.html')).href);
        this.assertNotIn('PRIVATE_', this.driver.page_source);
        this.choose('aws_organizations_account.production');
        const link = this.find('[data-viewer-selected] a[data-reference-attribute="deployment_scope"]');
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-account-panel'), 'true');
        this.assertIn('AWS Account deployment scope', this.find('#selection').text);
        const back = this.find('[data-viewer-selected] a[data-deployment-member]');
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", back);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), 'aws_organizations_account.production');
        this.load('tests/fixtures/organization-deployments-plan.json');
        this.assertFalse(this.driver.find_elements(By.CSS_SELECTOR, 'a[data-reference-attribute="deployment_scope"]'));
        this.assertIn('no visible verified match', this.find('#viewport').text);
    }
    test_escaped_long_addresses_modes_and_individual_logical_targets() {
        let address = 'module.app["a.b"].aws_iam_role.item["</script><script>window.pwned=1</script>&\\\"' + 'x'.repeat(100) + '"]';
        let plan = {'format_version': '1.2', 'resource_changes': [ {'address': address, 'type': 'aws_iam_role', 'change': {'actions': ['create'], 'after': {'secret': 'DO_NOT_EXPOSE'}}}, {'address': 'aws_iam_role.item', 'type': 'aws_iam_role'}, {'address': 'data.aws_iam_role.item', 'type': 'aws_iam_role', 'mode': 'data'}, ]};
        this.load('-', { input_plan: plan });
        this.assertIsNone(this.driver.execute_script('return window.pwned'));
        this.assertNotIn('DO_NOT_EXPOSE', this.driver.page_source);
        this.assertEqual(len(this.search('managed')), 2);
        this.assertEqual(len(this.search('data')), 1);
        let selected = this.choose('module.app');
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-terraform-address'), address);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('data-placement'), 'logical');
        this.driver.execute_script("const row=document.getElementById(arguments[0]); const group=document.createElementNS('http://www.w3.org/2000/svg','g'); row.parentNode.insertBefore(group,row); group.append(row); group.setAttribute('data-type-group','aws_iam_role');", selected);
        this.find('#clear').click();
        this.assertEqual(selected, this.choose('module.app'));
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-viewer-selected]')), 1);
    }
    test_rds_global_membership_preserves_state_and_embedded_selection() {
        this.load('--state', 'one=tests/fixtures/rds-global-plan.json', '--state', 'two=tests/fixtures/rds-global-plan.json');
        this.choose('one:aws_rds_cluster.east');
        let link = this.find('[data-viewer-selected] a[data-reference-attribute="global_cluster_identifier"]');
        let target = this.driver.execute_script("return arguments[0].getAttribute('href').slice(1)", link);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", link);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), target);
        this.assertIn('one', this.find('#selection').text);
        this.assertIn('aws_rds_global_cluster.world[0]', this.find('#selection').text);
        this.choose('two:aws_rds_cluster_instance.west[0]');
        this.assertIn('aws_rds_cluster_instance.west[0]', this.find('#selection').text);
        let broken = this.driver.execute_script("return Array.from(document.querySelectorAll('#viewport a[href]')).filter(a=>!document.getElementById(a.getAttribute('href').slice(1))).length");
        this.assertEqual(broken, 0);
        this.load('tests/fixtures/rds-global-plan.json', '--focus', 'aws_rds_cluster.east', '--focus-depth', '0');
        this.assertEqual(this.driver.find_elements(By.CSS_SELECTOR, 'a[data-reference-attribute="global_cluster_identifier"]').length, 0);
    }
    test_filtered_and_unresolved_targets_do_not_gain_navigation() {
        this.load('tests/fixtures/viewer-plan.json', '--focus', 'aws_ecs_service.app', '--focus-depth', '0');
        let resources = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-data').textContent)");
        this.assertEqual(len(resources), len(this.driver.find_elements(By.CSS_SELECTOR, '#results button')));
        let broken = this.driver.execute_script("return Array.from(document.querySelectorAll('#viewport a[href]')).filter(a=>!document.getElementById(a.getAttribute('href').slice(1))).length");
        this.assertEqual(broken, 0);
    }
    test_duplicate_state_addresses_deposed_objects_and_embedded_routes() {
        this.load('--state', 'one=tests/fixtures/deposed-plan.json', '--state', 'two=tests/fixtures/deposed-plan.json');
        let resources = this.driver.execute_script("return JSON.parse(document.getElementById('viewer-data').textContent)");
        let first = resources.find(r => r['state'] == 'one' && r['deposed']);
        let second = resources.find(r => r['state'] == 'two' && r['address'] == first['address'] && r['deposed'] == first['deposed']);
        this.assertNotEqual(first['id'], second['id']);
        this.assertEqual(first['id'], this.choose('one:' + first['address'] + ' ' + first['deposed']));
        this.assertEqual(second['id'], this.choose('two:' + second['qualified'] + ' ' + second['deposed']));
        this.load('tests/fixtures/routes-plan.json');
        let route = this.find('[data-embedded-route]');
        this.assertEqual(route.get_attribute('id'), this.choose(route.get_attribute('data-terraform-address')));
        this.assertIn('Outgoing rendered edges', this.find('#selection').text);
        let next_hop = this.find('[data-embedded-route] [data-relationship-select]');
        let entry_id = this.driver.execute_script("return arguments[0].getAttribute('href').slice(1)", next_hop);
        this.driver.execute_script("arguments[0].dispatchEvent(new MouseEvent('click', {bubbles:true,cancelable:true}))", next_hop);
        this.assertEqual(this.find('[data-viewer-selected]').get_attribute('id'), entry_id);
        let paths = this.driver.find_elements(By.CSS_SELECTOR, 'path[data-viewer-edge]');
        this.assertEqual(len(paths), 1);
        this.assertEqual(paths[0].get_attribute('data-directionality'), 'directed');
        this.assertTrue(paths[0].get_attribute('marker-end'));
        this.assertEqual(len(this.driver.find_elements(By.CSS_SELECTOR, '[data-relationship-marker] [data-viewer-related]')), 2);
    }
}

async function main() {
    let driver;
    const temp = mkdtempSync(join(tmpdir(), 'planorama-viewer-'));
    let failed = 0;
    try {
        driver = await Driver.start();
        driver.execute_cdp_cmd('Network.enable', {});
        driver.execute_cdp_cmd('Network.emulateNetworkConditions', {offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0});
        const suite = new ViewerTests(driver, temp);
        const cases = Object.getOwnPropertyNames(ViewerTests.prototype).filter(name => name.startsWith('test_'));
        for (const name of cases) {
            try {
                try { suite[name](); } finally { suite.check_logs(); }
                console.log('PASS ' + name);
            } catch (error) { failed++; console.error('FAIL ' + name, error); }
        }
        console.log(cases.length + ' cases, ' + failed + ' failures');
    } finally {
        try { if (driver) await driver.quit(); }
        finally { rmSync(temp, {recursive: true, force: true}); }
    }
    if (failed) process.exitCode = 1;
}
if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
module.exports = { ViewerTests };
