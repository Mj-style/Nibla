// Names each test as it starts and ends, so test.mjs can say which one was running when time ran out.
// Node's own output names a test only when it ends.
export default async function* started(events) {
  for await (const { type, data } of events) {
    if (type === 'test:dequeue') {
      yield `started: ${data.name}\n`;
    } else if (type === 'test:complete') {
      yield `ended: ${data.name}\n`;
    }
  }
}
