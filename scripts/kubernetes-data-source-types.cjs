const fs = require('node:fs');
const schema = JSON.parse(fs.readFileSync(0, 'utf8'));
const provider = schema.provider_schemas['registry.terraform.io/hashicorp/kubernetes'];
process.stdout.write(JSON.stringify(Object.keys(provider.data_source_schemas).sort(), null, 2) + '\n');
