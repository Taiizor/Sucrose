// The worker of index.html (plan 06-30): answers a number with the next one and says what it could fetch.
'use strict';

self.onmessage = function (event) {
  fetch('facts.json')
    .then(function (response) { return response.json(); })
    .then(function (facts) { return facts.name; }, function (error) { return 'error: ' + error.message; })
    .then(function (fetched) {
      self.postMessage({
        answer: event.data + 1,
        fetched: fetched,
        origin: self.location.origin,
        secure: self.isSecureContext
      });
    });
};
