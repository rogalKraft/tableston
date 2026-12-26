// UPDATE_KEY=<PEM> node tools/sign-update.js Tableston-Setup-1.2.3.exe
// Writes <setup>.sig, without which host/src/update.rs does not start a downloaded setup.
const crypto = require('crypto'), fs = require('fs'), path = require('path');
const setup = process.argv[2], file = path.basename(setup);
const version = /^Tableston-Setup-(\d+\.\d+\.\d+)\.exe$/.exec(file)?.[1];
if (!version) throw new Error(`${file}: not a setup`);
if (!process.env.UPDATE_KEY) throw new Error('UPDATE_KEY is missing, see docs/build.md');
const key = crypto.createPrivateKey(process.env.UPDATE_KEY);
const { x, y } = crypto.createPublicKey(key).export({ format: 'jwk' });
const known = fs.readFileSync(path.join(__dirname, '../host/assets/update-key.pub'), 'utf8').trim();
if (Buffer.concat([x, y].map((v) => Buffer.from(v, 'base64url'))).toString('hex') !== known) {
  throw new Error('UPDATE_KEY does not belong to host/assets/update-key.pub: the programs out there would refuse the update');
}
const sha = crypto.createHash('sha256').update(fs.readFileSync(setup)).digest('hex');
const text = `usbcd-update 1\nversion ${version}\nfile ${file}\nsha256 ${sha}\n`;
const signature = crypto.sign('sha256', Buffer.from(text), { key, dsaEncoding: 'ieee-p1363' }).toString('hex');
fs.writeFileSync(`${setup}.sig`, `${text}signature ${signature}\n`);
console.log(`${file}.sig`);
