// Local SMTP sink for e2e runs: accepts every message and appends it to a file, each followed by
// a line "=====". Usage: node e2e/smtp-sink.mjs <mail log path> [port, default 1025]
import { appendFileSync } from 'node:fs';
import { createServer } from 'node:net';

const [file, port = '1025'] = process.argv.slice(2);
if (!file) {
  console.error('usage: node e2e/smtp-sink.mjs <mail log path> [port]');
  process.exit(2);
}

createServer((socket) => {
  let buffer = '';
  let data = null;
  const reply = (line) => socket.write(`${line}\r\n`);
  reply('220 sink');
  socket.on('data', (chunk) => {
    buffer += chunk.toString('utf8');
    let nl;
    while ((nl = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, nl + 1);
      buffer = buffer.slice(nl + 1);
      if (data !== null) {
        if (line === '.\r\n' || line === '.\n') {
          appendFileSync(file, `${data.join('')}\n=====\n`);
          data = null;
          reply('250 ok');
        } else {
          data.push(line);
        }
        continue;
      }
      const cmd = line.trim().toUpperCase();
      if (cmd === 'DATA') {
        data = [];
        reply('354 go');
      } else if (cmd === 'QUIT') {
        reply('221 bye');
        socket.end();
      } else {
        reply('250 ok');
      }
    }
  });
  socket.on('error', () => {});
}).listen(Number(port), '127.0.0.1');
