import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';
import './styles/page.css';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Inkwell: #app element is missing');
}

mount(App, { target });
