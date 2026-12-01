// Sucrose page volume (D-045, FLAG-04-51). Runs in every document and frame of a WebView2 theme page (a Web theme or a URL)
// before the page's own scripts, and applies the wallpaper volume inside the page: the audio sessions of the shared WebView2
// Runtime executable stay at full level, so a renderer killed with its service leaves no lowered level behind.
//
// The factor (0..1) scales every HTMLMediaElement's output (the page still reads back the volume it set) and Web Audio sent to
// an AudioContext's destination (through one gain node per context). A frame gets the factor from its parent window by
// postMessage; the only thing the page ever sees is the hidden name window.__SucrosePageVolume.
(function () {
  'use strict';
  var START = __SUCROSE_PAGE_VOLUME_FACTOR__;
  var NAME = '__SucrosePageVolume';
  var ASK = '__SucrosePageVolumeAsk';

  function clamp(value) {
    var number = Number(value);
    if (!(number >= 0)) {
      return 0;
    }
    return number > 1 ? 1 : number;
  }

  // A second registration of the shim (the level changed) only sets the factor again.
  if (Object.prototype.hasOwnProperty.call(window, NAME)) {
    try {
      window[NAME].set(START);
    } catch (error) {
      // The name is the page's own: nothing to do.
    }
    return;
  }

  var factor = clamp(START);
  var isTop = window.parent === window;
  var hasRefs = typeof WeakRef === 'function';

  function wrap(object) {
    return hasRefs ? new WeakRef(object) : { deref: function () { return object; } };
  }

  // --- HTMLMediaElement: the page's volume is kept per element, the native volume is that times the factor.
  var mediaDescriptor = typeof HTMLMediaElement === 'function'
    ? Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'volume')
    : undefined;
  var pageVolumes = new WeakMap();
  var tracked = [];
  var nativeGet = mediaDescriptor && mediaDescriptor.get;
  var nativeSet = mediaDescriptor && mediaDescriptor.set;

  function applyToElement(element) {
    if (!pageVolumes.has(element)) {
      if (factor === 1) {
        return;
      }
      pageVolumes.set(element, nativeGet.call(element));
    }
    try {
      nativeSet.call(element, pageVolumes.get(element) * factor);
    } catch (error) {
      // An element that refuses a volume keeps the one it has.
    }
  }

  function track(element) {
    if (!nativeSet || tracked.some(function (ref) { return ref.deref() === element; })) {
      applyToElement(element);
      return;
    }
    tracked.push(wrap(element));
    applyToElement(element);
  }

  function applyToMedia() {
    if (!nativeSet) {
      return;
    }
    var seen = [];
    tracked = tracked.filter(function (ref) {
      var element = ref.deref();
      if (element) {
        seen.push(element);
      }
      return Boolean(element);
    });
    var inDocument = document.querySelectorAll ? document.querySelectorAll('audio,video') : [];
    for (var index = 0; index < inDocument.length; index += 1) {
      if (seen.indexOf(inDocument[index]) < 0) {
        seen.push(inDocument[index]);
      }
    }
    seen.forEach(applyToElement);
  }

  if (mediaDescriptor && nativeGet && nativeSet) {
    Object.defineProperty(HTMLMediaElement.prototype, 'volume', {
      configurable: true,
      enumerable: mediaDescriptor.enumerable,
      get: function () {
        return pageVolumes.has(this) ? pageVolumes.get(this) : nativeGet.call(this);
      },
      set: function (value) {
        var number = Number(value);
        if (!(number >= 0 && number <= 1)) {
          // The native setter throws the error a page expects for a value outside 0..1 or not a number.
          nativeSet.call(this, value);
          return;
        }
        pageVolumes.set(this, number);
        nativeSet.call(this, number * factor);
        track(this);
      },
    });
    var nativePlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      track(this);
      return nativePlay.apply(this, arguments);
    };
    var onPlay = function (event) {
      if (typeof HTMLMediaElement === 'function' && event.target instanceof HTMLMediaElement) {
        track(event.target);
      }
    };
    document.addEventListener('play', onPlay, true);
    document.addEventListener('playing', onPlay, true);
  }

  // --- Web Audio: what is connected to an AudioContext's destination goes through one gain node per context.
  var gains = new WeakMap();
  var contexts = [];

  function isLiveDestination(node) {
    if (typeof AudioDestinationNode !== 'function' || !(node instanceof AudioDestinationNode)) {
      return false;
    }
    var context = node.context;
    return !(typeof OfflineAudioContext === 'function' && context instanceof OfflineAudioContext);
  }

  function gainFor(destination) {
    var context = destination.context;
    var gain = gains.get(context);
    if (!gain) {
      gain = context.createGain();
      gain.gain.value = factor;
      nativeConnect.call(gain, destination);
      gains.set(context, gain);
      contexts.push(wrap(context));
    }
    return gain;
  }

  var nativeConnect = typeof AudioNode === 'function' ? AudioNode.prototype.connect : undefined;
  var nativeDisconnect = typeof AudioNode === 'function' ? AudioNode.prototype.disconnect : undefined;

  function applyToGains() {
    contexts = contexts.filter(function (ref) {
      var context = ref.deref();
      var gain = context && gains.get(context);
      if (gain) {
        try {
          gain.gain.value = factor;
        } catch (error) {
          // A closed context has nothing left to scale.
        }
      }
      return Boolean(context);
    });
  }

  if (nativeConnect && nativeDisconnect) {
    AudioNode.prototype.connect = function (destination) {
      if (isLiveDestination(destination)) {
        var rest = Array.prototype.slice.call(arguments, 1);
        var gain;
        try {
          gain = gainFor(destination);
        } catch (error) {
          return nativeConnect.apply(this, arguments);
        }
        nativeConnect.apply(this, [gain].concat(rest));
        return destination;
      }
      return nativeConnect.apply(this, arguments);
    };
    AudioNode.prototype.disconnect = function (destination) {
      if (isLiveDestination(destination)) {
        var gain = gains.get(destination.context);
        var rest = Array.prototype.slice.call(arguments, 1);
        if (gain) {
          return nativeDisconnect.apply(this, [gain].concat(rest));
        }
      }
      return nativeDisconnect.apply(this, arguments);
    };
  }

  // --- Frames: the level goes down by postMessage, from the parent window only.
  function tellFrames() {
    for (var index = 0; index < window.frames.length; index += 1) {
      try {
        window.frames[index].postMessage({ __SucrosePageVolume: factor }, '*');
      } catch (error) {
        // A frame that is gone gets nothing.
      }
    }
  }

  function setFactor(value) {
    factor = clamp(value);
    applyToMedia();
    applyToGains();
    tellFrames();
  }

  window.addEventListener('message', function (event) {
    var data = event.data;
    if (!data || typeof data !== 'object') {
      return;
    }
    if (!isTop && event.source === window.parent && typeof data[NAME] === 'number') {
      event.stopImmediatePropagation();
      setFactor(data[NAME]);
      return;
    }
    if (data[ASK] === true) {
      for (var index = 0; index < window.frames.length; index += 1) {
        if (window.frames[index] === event.source) {
          event.stopImmediatePropagation();
          try {
            event.source.postMessage({ __SucrosePageVolume: factor }, '*');
          } catch (error) {
            // The frame is gone.
          }
          return;
        }
      }
    }
  }, true);

  Object.defineProperty(window, NAME, {
    value: Object.freeze({
      set: setFactor,
      get: function () {
        return factor;
      },
    }),
    enumerable: false,
    writable: false,
    configurable: false,
  });

  if (!isTop) {
    try {
      window.parent.postMessage({ __SucrosePageVolumeAsk: true }, '*');
    } catch (error) {
      // The parent is not reachable: the level of the registration stays.
    }
  }
})();
