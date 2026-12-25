// RoundCSoftGl.c: part of the throwaway libVLC probe of Round C (plan 06-31).
//
// Both macOS video outputs of libVLC 3.0.24 ask for accelerated OpenGL and give up without it, and the GitHub-hosted
// macOS images have none (06-PROBE.md). This library, inserted into the probe program only, keeps the request as it is
// and, when it is refused, asks again for Apple's software renderer. It says whether libVLC draws into a view once it
// has a context; it is not product code. libVLC names no OpenGL profile. A refused request for a 3.2 core context is
// mpv's (sucrose-engine-mpv/src/macos.rs), which then asks for the software renderer itself: the refusal stays, or mpv
// would draw with a context of another profile than its own.
//
// Built by .github/workflows/macos-probe.yml with: clang -dynamiclib -framework OpenGL

#include <OpenGL/CGLRenderers.h>
#include <OpenGL/OpenGL.h>
#include <stdio.h>

static int wants_core_profile(const CGLPixelFormatAttribute *attributes) {
  for (; attributes && *attributes; attributes++) {
    if (attributes[0] == kCGLPFAOpenGLProfile &&
        attributes[1] == (CGLPixelFormatAttribute)kCGLOGLPVersion_3_2_Core) {
      return 1;
    }
  }
  return 0;
}

static CGLError choose(const CGLPixelFormatAttribute *attributes, CGLPixelFormatObj *format, GLint *count) {
  CGLError error = CGLChoosePixelFormat(attributes, format, count);
  if ((error == kCGLNoError && *format) || wants_core_profile(attributes)) {
    return error;
  }
  const CGLPixelFormatAttribute software[] = {
      kCGLPFADoubleBuffer, kCGLPFARendererID, (CGLPixelFormatAttribute)kCGLRendererGenericFloatID,
      kCGLPFAColorSize, (CGLPixelFormatAttribute)24, kCGLPFAAlphaSize, (CGLPixelFormatAttribute)8,
      kCGLPFADepthSize, (CGLPixelFormatAttribute)24, (CGLPixelFormatAttribute)0};
  fprintf(stderr, "soft-gl: the pixel format was refused (%d), asking for the software renderer\n", (int)error);
  return CGLChoosePixelFormat(software, format, count);
}

__attribute__((used, section("__DATA,__interpose"))) static const void *interposed[] = {
    (const void *)choose, (const void *)CGLChoosePixelFormat};
