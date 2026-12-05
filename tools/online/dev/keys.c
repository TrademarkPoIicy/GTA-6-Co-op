// keys.exe <vk hex>[:hold ms] ... : presses and releases each key in turn, 150 ms apart.
// For the off-screen test game (offscreen.sh keys ...): 0d is Enter, 70 is F1.
// Build: x86_64-w64-mingw32-gcc -O1 -o keys.exe keys.c
#include <windows.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
  for (int i = 1; i < argc; i++) {
    char *colon = strchr(argv[i], ':');
    int hold = colon ? atoi(colon + 1) : 80;
    BYTE vk = (BYTE)strtoul(argv[i], NULL, 16);
    BYTE scan = (BYTE)MapVirtualKeyA(vk, 0);
    keybd_event(vk, scan, 0, 0);
    Sleep(hold);
    keybd_event(vk, scan, KEYEVENTF_KEYUP, 0);
    Sleep(150);
  }
  return 0;
}
