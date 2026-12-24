// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-ins for parts of //base that the compared sources link against but
// that do not affect their results.

#include <stdlib.h>

#include "base/check_op.h"
#include "base/feature_list.h"
#include "base/location.h"
#include "base/logging.h"
#include "base/process/memory.h"
#include "base/synchronization/lock_impl.h"

namespace logging {

// Logging is off. The compared code never reads what it logs.
bool ShouldCreateLogMessage(int) {
  return false;
}
LogMessage::LogMessage(const char* file, int line, LogSeverity severity)
    : severity_(severity), file_(file), line_(line) {}
LogMessage::~LogMessage() = default;
std::string SystemErrorCodeToString(SystemErrorCode) {
  return {};
}

// Only called once a CHECK has failed, which stops the program.
char* CheckOpValueStr(int) {
  __builtin_trap();
}
char* CreateCheckOpLogMessageString(const char*, char*, char*) {
  __builtin_trap();
}
LogMessage* CheckError::CheckOp(char*,
                                base::NotFatalUntil,
                                const base::Location&) {
  __builtin_trap();
}
CheckError::CheckError(LogMessage*) {
  __builtin_trap();
}
CheckError::~CheckError() {
  __builtin_trap();
}

}  // namespace logging

namespace base::internal {

// The drivers have one thread.
LockImpl::LockImpl() : native_handle_(PTHREAD_MUTEX_INITIALIZER) {}
LockImpl::~LockImpl() = default;
void LockImpl::LockInternal(LockMetricTagPtr) {
  pthread_mutex_lock(&native_handle_);
}

}  // namespace base::internal

namespace base {

// Only used by a failed CHECK.
Location Location::CurrentWithoutFunctionName(const char*, int) {
  __builtin_trap();
}

bool UncheckedMalloc(size_t size, void** result) {
  *result = malloc(size);
  return *result != nullptr;
}
void UncheckedFree(void* memory) {
  free(memory);
}

// Every feature has its default state.
FeatureState Feature::GetDefaultState() const {
  return static_cast<FeatureState>(
      internal::GetFeatureDefaultStateTag(tagged_state));
}
bool FeatureList::IsEnabled(const Feature& feature) {
  return feature.GetDefaultState() == FEATURE_ENABLED_BY_DEFAULT;
}

}  // namespace base
