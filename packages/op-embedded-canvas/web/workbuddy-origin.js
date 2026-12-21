// Keep the OAuth browser, callback and session on a single first-party origin.
// WorkBuddy's packaged desktop view defaults to the mainland endpoint.
export function agentService(origin) {
  const domain =
    origin === 'https://op.zseven.tech' ? 'https://op.zseven.tech' : 'https://op.zseven.cn';
  return domain + '/api/v1/workbuddy';
}
