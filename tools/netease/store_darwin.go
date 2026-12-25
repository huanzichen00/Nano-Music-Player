//go:build darwin && cgo

package main

/*
#cgo LDFLAGS: -framework Security -framework CoreFoundation
#include <Security/Security.h>

static CFMutableDictionaryRef key(void) {
    CFMutableDictionaryRef q = CFDictionaryCreateMutable(NULL, 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    CFDictionarySetValue(q, kSecClass, kSecClassGenericPassword);
    CFDictionarySetValue(q, kSecAttrService, CFSTR("org.nano.music-player.netease"));
    CFDictionarySetValue(q, kSecAttrAccount, CFSTR("NetEase Music"));
    return q;
}
static OSStatus readLogin(void **bytes, int *size) {
    CFMutableDictionaryRef q = key();
    CFDictionarySetValue(q, kSecReturnData, kCFBooleanTrue);
    CFTypeRef result = NULL;
    OSStatus status = SecItemCopyMatching(q, &result);
    if (status == errSecSuccess) {
        *size = (int)CFDataGetLength(result);
        *bytes = malloc(*size);
        if (*bytes) memcpy(*bytes, CFDataGetBytePtr(result), *size);
        else status = errSecAllocate;
        CFRelease(result);
    }
    CFRelease(q);
    return status;
}
static OSStatus saveLogin(const void *bytes, int size) {
    CFMutableDictionaryRef q = key();
    CFDataRef data = CFDataCreate(NULL, bytes, size);
    CFMutableDictionaryRef changes = CFDictionaryCreateMutable(NULL, 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    CFDictionarySetValue(changes, kSecValueData, data);
    OSStatus status = SecItemUpdate(q, changes);
    if (status == errSecItemNotFound) {
        CFDictionarySetValue(q, kSecValueData, data);
        status = SecItemAdd(q, NULL);
    }
    CFRelease(data);
    CFRelease(changes);
    CFRelease(q);
    return status;
}
static OSStatus deleteLogin(void) {
    CFMutableDictionaryRef q = key();
    OSStatus status = SecItemDelete(q);
    CFRelease(q);
    return status;
}
*/
import "C"
import "unsafe"

type keychain struct{}

func systemStore() credentialStore { return keychain{} }
func (keychain) read() ([]byte, bool) {
	var data unsafe.Pointer
	var size C.int
	status := C.readLogin(&data, &size)
	if status != C.errSecSuccess {
		return nil, status == C.errSecItemNotFound
	}
	defer C.free(data)
	return C.GoBytes(data, size), true
}

func (keychain) write(data []byte) bool {
	return len(data) > 0 && C.saveLogin(unsafe.Pointer(&data[0]), C.int(len(data))) == C.errSecSuccess
}
func (keychain) remove() bool {
	status := C.deleteLogin()
	return status == C.errSecSuccess || status == C.errSecItemNotFound
}
