import { StatusBar } from 'expo-status-bar';
import type { ReactNode } from 'react';
import { KeyboardAvoidingView, Platform, ScrollView, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { color, space, type } from '../theme';
import { Logo } from './Logo';
import { Card } from './kit';

/** Centred card used by sign-in, activation and password reset on every layout. */
export function AuthCard({ title, intro, children }: { title: string; intro?: string; children: ReactNode }) {
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: color.brand }}>
      <StatusBar style="light" />
      <KeyboardAvoidingView style={{ flex: 1 }} behavior={Platform.OS === 'ios' ? 'padding' : undefined}>
        <ScrollView
          contentContainerStyle={{ flexGrow: 1, justifyContent: 'center', padding: space.lg, gap: space.xl }}
          keyboardShouldPersistTaps="handled"
        >
          <View style={{ alignItems: 'center' }}>
            <Logo size={48} inverse />
          </View>
          <Card style={{ width: '100%', maxWidth: 420, alignSelf: 'center', gap: space.lg }}>
            <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
              {title}
            </Text>
            {intro ? <Text style={[type.body, { color: color.text }]}>{intro}</Text> : null}
            {children}
          </Card>
        </ScrollView>
      </KeyboardAvoidingView>
    </SafeAreaView>
  );
}
