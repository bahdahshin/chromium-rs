// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-ins for parts of //base that the compared sources link against but
// that do not affect their results.

#include <stdlib.h>

#include "base/feature_list.h"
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
