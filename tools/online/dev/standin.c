// A stand-in for a running game, for trying the app's attach without one:
// it loads the stand-in title image (standin_title.py) and calls its two
// commands without pause from several threads, as the title's scripts call
// them, while more threads come and go. Every call must answer 42, before,
// during and after the app changes the commands' first bytes.
//
//   standin.exe <stand-in title image> [seconds] [window [width height [picture.bmp]]]
//
// With "window" it also opens a window as a game has one, for the indicator
// to sit on: plain blue and 1280 by 720 inside, or, with a size, without a
// frame at the screen's corner in that size, showing the picture (a picture
// of the real game, to see the indicator as it is there).
//
// Once a second it says how many calls were made, how many answered wrong,
// and how each command begins (56 as the title has it, e9 once ridden on).
// It ends with 0 if no call answered wrong.
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
  unsigned long long *args, *results;
  int args_len, results_len;
} Context;
typedef void (*Command)(Context *);

static Command commands[2];
static volatile LONG64 calls, wrong;
static volatile LONG stop;

static void call_both(void) {
  unsigned long long args[8] = {0}, results[4];
  for (int k = 0; k < 2; k++) {
    Context context = {args, results, 0, 4};
    results[0] = 0;
    commands[k](&context);
    if (results[0] != 42) InterlockedIncrement64(&wrong);
    InterlockedIncrement64(&calls);
  }
}

static DWORD WINAPI script(void *unused) {
  (void)unused;
  while (!stop) call_both();
  return 0;
}

static DWORD WINAPI brief(void *unused) {
  (void)unused;
  for (int k = 0; k < 2000; k++) call_both();
  return 0;
}

// Threads that come and go, as a game's workers do.
static DWORD WINAPI churn(void *unused) {
  (void)unused;
  while (!stop) {
    HANDLE thread = CreateThread(NULL, 0, brief, NULL, 0, NULL);
    if (thread) CloseHandle(thread);
    Sleep(3);
  }
  return 0;
}

static int window_width, window_height;
static HBITMAP window_picture;

static LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM w, LPARAM l) {
  if (message == WM_DESTROY) {
    PostQuitMessage(0);
    return 0;
  }
  if (message == WM_PAINT && window_picture) {
    PAINTSTRUCT paint;
    HDC dc = BeginPaint(window, &paint), from = CreateCompatibleDC(dc);
    BITMAP size;
    GetObjectA(window_picture, sizeof size, &size);
    HGDIOBJ was = SelectObject(from, window_picture);
    SetStretchBltMode(dc, HALFTONE);
    StretchBlt(dc, 0, 0, window_width, window_height, from, 0, 0, size.bmWidth, size.bmHeight, SRCCOPY);
    SelectObject(from, was);
    DeleteDC(from);
    EndPaint(window, &paint);
    return 0;
  }
  return DefWindowProcA(window, message, w, l);
}

// The game's window: plain blue and 1280 by 720 inside, or as asked for.
static DWORD WINAPI window_thread(void *unused) {
  (void)unused;
  WNDCLASSA kind = {0};
  kind.lpfnWndProc = window_proc;
  kind.hInstance = GetModuleHandleA(NULL);
  kind.lpszClassName = "standin-game";
  kind.hbrBackground = CreateSolidBrush(RGB(40, 70, 110));
  kind.hCursor = LoadCursor(NULL, IDC_ARROW);
  RegisterClassA(&kind);
  if (window_width) {
    CreateWindowExA(0, "standin-game", "stand-in game", WS_POPUP | WS_VISIBLE, 0, 0, window_width, window_height,
                    NULL, NULL, kind.hInstance, NULL);
  } else {
    RECT frame = {0, 0, 1280, 720};
    AdjustWindowRect(&frame, WS_OVERLAPPEDWINDOW, FALSE);
    CreateWindowExA(0, "standin-game", "stand-in game", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 120, 90,
                    frame.right - frame.left, frame.bottom - frame.top, NULL, NULL, kind.hInstance, NULL);
  }
  MSG message;
  while (GetMessageA(&message, NULL, 0, 0) > 0) {
    TranslateMessage(&message);
    DispatchMessageA(&message);
  }
  return 0;
}

int main(int argc, char **argv) {
  if (argc < 2) {
    fprintf(stderr, "usage: standin.exe <stand-in title image> [seconds] [window [width height [picture.bmp]]]\n");
    return 2;
  }
  if (argc > 5) {
    window_width = atoi(argv[4]);
    window_height = atoi(argv[5]);
  }
  if (argc > 6) window_picture = (HBITMAP)LoadImageA(NULL, argv[6], IMAGE_BITMAP, 0, 0, LR_LOADFROMFILE);
  if (argc > 3) CloseHandle(CreateThread(NULL, 0, window_thread, NULL, 0, NULL));
  int seconds = argc > 2 ? atoi(argv[2]) : 120;
  unsigned char *image = (unsigned char *)LoadLibraryA(argv[1]);
  if (!image) {
    fprintf(stderr, "the stand-in title image did not load (error %lu)\n", GetLastError());
    return 2;
  }
  commands[0] = (Command)(image + 0x3e85810);
  commands[1] = (Command)(image + 0x3c07510);
  HANDLE threads[5];
  for (int k = 0; k < 4; k++) threads[k] = CreateThread(NULL, 0, script, NULL, 0, NULL);
  threads[4] = CreateThread(NULL, 0, churn, NULL, 0, NULL);
  printf("stand-in game: process %lu, title image at %p\n", GetCurrentProcessId(), (void *)image);
  fflush(stdout);
  for (int second = 1; second <= seconds; second++) {
    Sleep(1000);
    printf("%3d s: %lld calls, %lld wrong, the commands begin %02x and %02x\n", second,
           (long long)calls, (long long)wrong, image[0x3e85810], image[0x3c07510]);
    fflush(stdout);
  }
  InterlockedExchange(&stop, 1);
  WaitForMultipleObjects(5, threads, TRUE, 5000);
  printf("done: %lld calls, %lld wrong\n", (long long)calls, (long long)wrong);
  return wrong != 0;
}
